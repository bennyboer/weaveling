use std::ops::Deref;

use std::collections::BTreeMap;
use transacting::{Transaction, Transactions, Tried};

use accounts_core::{
    AccountCatalog, AccountId, AccountName, AccountSummary, CatalogError, DeletionAskedBy,
    EmailAddress, InProject, Lock, LockKind, LockReason, PendingDeletion,
};
use eventsourcing::Version;
use time::OffsetDateTime;

const LAID_AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: AccountCatalog;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            catalog: self.store(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    transactions: &'a dyn Transactions,
}

impl<C: AccountCatalog> Committing<'_, C> {
    pub async fn holding(
        &self,
        project: &str,
        account: &AccountId,
        version: u64,
        held: Option<InProject>,
    ) {
        self.holding_at(project, account, version, held, LAID_AT)
            .await;
    }

    pub async fn holding_at(
        &self,
        project: &str,
        account: &AccountId,
        version: u64,
        held: Option<InProject>,
        at: OffsetDateTime,
    ) {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_holding(
                    transaction,
                    project,
                    account,
                    Version::of(version),
                    held,
                    at,
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("remembering should succeed");
    }

    pub async fn trash(&self, project: &str, version: u64, in_the_trash: bool) {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_trash(transaction, project, Version::of(version), in_the_trash)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("remembering should succeed");
    }

    pub async fn forget_trash(&self, project: &str, version: u64, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget_trash(transaction, project, Version::of(version), at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed");
    }

    pub async fn forget(&self, account: &AccountId) {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed");
    }

    pub async fn disbanded(&self, project: &str, version: u64) {
        self.disbanded_at(project, version, LAID_AT).await;
    }

    pub async fn disbanded_at(&self, project: &str, version: u64, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_disbanded(transaction, project, Version::of(version), at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("remembering should succeed");
    }

    pub async fn forget_tombstones_laid_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(forgotten)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed")
    }

    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub fn uncommitted(&self) -> &C {
        self.catalog
    }

    pub async fn remember(&self, summary: &AccountSummary) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

impl<C> Deref for Committing<'_, C> {
    type Target = C;

    fn deref(&self) -> &C {
        self.catalog
    }
}

pub fn a_summary(id: AccountId, email: &str) -> AccountSummary {
    AccountSummary {
        id,
        version: Version::of(1),
        name: AccountName::new("Ada Lovelace").expect("a plain name"),
        email: EmailAddress::new(email).expect("a plain address"),
        verified: false,
        operator: false,
        signed_up_at: clock::at(1_000),
        locks: BTreeMap::new(),
        second_factor: false,
        deletion: None,
    }
}

fn an_account_signed_up_at(seconds: i64) -> AccountId {
    AccountId::generate(clock::at(seconds))
}

async fn listed(catalog: &Committing<'_, impl AccountCatalog>) -> Vec<AccountSummary> {
    catalog
        .listed_after(None, 100)
        .await
        .expect("listing should succeed")
}

pub async fn a_remembered_account_is_listed_as_it_was(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a summary of a locked operator with a second factor, the operator asking for it to be deleted
    let summary = AccountSummary {
        version: Version::of(4),
        verified: false,
        operator: true,
        second_factor: true,
        deletion: Some(PendingDeletion {
            until: clock::at(1_702_592_000),
            asked_by: DeletionAskedBy::Operator,
        }),
        signed_up_at: clock::at(1_700_000_000),
        locks: BTreeMap::from([(
            LockKind::Operator,
            Lock {
                reason: LockReason::new("Sent spam.\nTwice.").expect("a plain reason"),
                since: clock::at(1_700_086_400),
            },
        )]),
        ..a_summary(an_account_signed_up_at(1_000), "ada@example.com")
    };

    // when: it is remembered
    catalog
        .remember(&summary)
        .await
        .expect("remembering should succeed");

    // then: it is listed as it was
    assert_eq!(listed(catalog).await, vec![summary]);
}

pub async fn an_empty_catalog_lists_nothing(catalog: &Committing<'_, impl AccountCatalog>) {
    // expect: an empty catalog lists nothing
    assert!(listed(catalog).await.is_empty());
}

pub async fn a_newer_summary_replaces_the_older(catalog: &Committing<'_, impl AccountCatalog>) {
    // given: a remembered summary of an account
    let id = an_account_signed_up_at(1_000);
    catalog
        .remember(&a_summary(id, "ada@example.com"))
        .await
        .expect("remembering should succeed");

    // when: a newer summary of it is remembered
    let newer = AccountSummary {
        version: Version::of(2),
        verified: true,
        ..a_summary(id, "ada@example.com")
    };
    catalog
        .remember(&newer)
        .await
        .expect("remembering should succeed");

    // then: only the newer is listed
    assert_eq!(listed(catalog).await, vec![newer]);

    // when: its deletion is asked by its holder, and then called off
    for deletion in [
        Some(PendingDeletion {
            until: clock::at(2_593_000),
            asked_by: DeletionAskedBy::Holder,
        }),
        None,
    ] {
        let asked = AccountSummary {
            version: Version::of(if deletion.is_some() { 3 } else { 4 }),
            verified: true,
            deletion,
            ..a_summary(id, "ada@example.com")
        };
        catalog
            .remember(&asked)
            .await
            .expect("remembering should succeed");

        // then: it is listed so
        assert_eq!(listed(catalog).await, vec![asked]);
    }
}

pub async fn an_older_summary_arriving_late_changes_nothing(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a remembered summary of an account
    let id = an_account_signed_up_at(1_000);
    let newer = AccountSummary {
        version: Version::of(3),
        verified: true,
        ..a_summary(id, "ada@example.com")
    };
    catalog
        .remember(&newer)
        .await
        .expect("remembering should succeed");

    // when: an older summary of it is remembered
    catalog
        .remember(&AccountSummary {
            version: Version::of(2),
            ..a_summary(id, "ada@example.com")
        })
        .await
        .expect("remembering should succeed");

    // then: the newer is still listed
    assert_eq!(
        listed(catalog).await,
        vec![newer],
        "messages may come late or twice, and an older account must not overwrite a newer"
    );
}

pub async fn the_newest_account_is_listed_first(catalog: &Committing<'_, impl AccountCatalog>) {
    // given: accounts remembered out of the order they signed up in
    for (seconds, email) in [
        (2_000, "grace@example.com"),
        (1_000, "ada@example.com"),
        (3_000, "hedy@example.com"),
    ] {
        catalog
            .remember(&a_summary(an_account_signed_up_at(seconds), email))
            .await
            .expect("remembering should succeed");
    }

    // when: they are listed
    let order: Vec<String> = listed(catalog)
        .await
        .iter()
        .map(|summary| summary.email.to_string())
        .collect();

    // then: the newest come first
    assert_eq!(
        order,
        ["hedy@example.com", "grace@example.com", "ada@example.com"]
    );
}

pub async fn a_page_holds_at_most_what_was_asked_and_the_next_goes_on_after_it(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: three remembered accounts
    for seconds in [1_000, 2_000, 3_000] {
        catalog
            .remember(&a_summary(
                an_account_signed_up_at(seconds),
                &format!("someone{seconds}@example.com"),
            ))
            .await
            .expect("remembering should succeed");
    }

    // when: a page of two is listed
    let first = catalog
        .listed_after(None, 2)
        .await
        .expect("listing should succeed");
    // and: the page after it
    let next = catalog
        .listed_after(Some(&first[1].id), 2)
        .await
        .expect("listing should succeed");

    // then: the first holds the two newest
    assert_eq!(
        first
            .iter()
            .map(|summary| summary.email.to_string())
            .collect::<Vec<_>>(),
        ["someone3000@example.com", "someone2000@example.com"]
    );
    // and: the next holds the rest
    assert_eq!(
        next.iter()
            .map(|summary| summary.email.to_string())
            .collect::<Vec<_>>(),
        ["someone1000@example.com"]
    );
}

pub async fn what_was_remembered_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: an account remembered in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .remember(
            &mut transaction,
            &a_summary(an_account_signed_up_at(1_000), "ada@example.com"),
        )
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nothing is listed
    assert!(listed(catalog).await.is_empty());
}

async fn to_hand_over(catalog: &impl AccountCatalog, account: &AccountId) -> Vec<String> {
    catalog
        .projects_to_hand_over(account)
        .await
        .expect("asking should succeed")
}

pub async fn only_projects_others_are_in_that_the_account_alone_owns_are_to_hand_over(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: ada and grace in projects of every kind
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_shared", &grace, 2, Some(InProject::Member))
        .await;
    catalog
        .holding("project_alone", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_co_owned", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_co_owned", &grace, 2, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_of_grace", &grace, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_of_grace", &ada, 2, Some(InProject::Member))
        .await;
    catalog
        .holding("project_left", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_left", &grace, 2, Some(InProject::Member))
        .await;
    catalog.holding("project_left", &grace, 3, None).await;

    // expect: ada hands over only the project others are in that she alone owns
    assert_eq!(
        to_hand_over(catalog.uncommitted(), &ada).await,
        vec!["project_shared".to_owned()]
    );
    // and: grace the one she alone owns with ada in it
    assert_eq!(
        to_hand_over(catalog.uncommitted(), &grace).await,
        vec!["project_of_grace".to_owned()]
    );
}

pub async fn changes_heard_out_of_order_end_as_if_heard_in_order(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: projects ada alone owns at first
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    catalog
        .holding("project_promoted", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_removed", &ada, 1, Some(InProject::Owner))
        .await;

    // when: grace is made an owner of one, heard before her joining it as an author
    catalog
        .holding("project_promoted", &grace, 5, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_promoted", &grace, 3, Some(InProject::Member))
        .await;
    // and: removed from the other, heard before her joining it
    catalog.holding("project_removed", &grace, 7, None).await;
    catalog
        .holding("project_removed", &grace, 3, Some(InProject::Member))
        .await;

    // then: she owns the first beside ada, and is gone from the second, so ada hands over neither
    assert!(
        to_hand_over(catalog.uncommitted(), &ada).await.is_empty(),
        "a change heard late must not undo a newer one"
    );
}

pub async fn a_project_disbanded_is_nothing_to_hand_over(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a project others are in that ada alone owns
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_shared", &grace, 2, Some(InProject::Member))
        .await;

    // when: its members are disbanded, the project deleted
    catalog.disbanded("project_shared", 3).await;

    // then: ada has nothing to hand over
    assert!(to_hand_over(catalog.uncommitted(), &ada).await.is_empty());
}

pub async fn a_holding_in_a_dropped_transaction_was_never_heard(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a project ada alone owns
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;

    // when: grace joining it is told in a transaction that is dropped
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .remember_holding(
            &mut transaction,
            "project_shared",
            &grace,
            Version::of(2),
            Some(InProject::Member),
            LAID_AT,
        )
        .await
        .expect("remembering should succeed");
    drop(transaction);

    // then: ada is alone in it, with nothing to hand over
    assert!(to_hand_over(catalog.uncommitted(), &ada).await.is_empty());
}

pub async fn projects_disbanded_and_members_gone_long_ago_are_forgotten_and_nothing_since(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: ada owning a project long disbanded that grace was in, and one disbanded lately
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    let bo = an_account_signed_up_at(3_000);
    for project in ["project_long_gone", "project_lately_gone"] {
        catalog
            .holding(project, &ada, 1, Some(InProject::Owner))
            .await;
        catalog
            .holding(project, &grace, 2, Some(InProject::Member))
            .await;
    }
    catalog
        .disbanded_at("project_long_gone", 3, clock::at(1_000))
        .await;
    catalog
        .disbanded_at("project_lately_gone", 3, clock::at(5_000))
        .await;
    // and: in a project still there, which ada alone owns, bo gone long ago, grace gone lately, cy gone long ago and back since
    let cy = an_account_signed_up_at(4_000);
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding_at("project_shared", &bo, 2, None, clock::at(1_000))
        .await;
    catalog
        .holding_at("project_shared", &grace, 3, None, clock::at(5_000))
        .await;
    catalog
        .holding_at("project_shared", &cy, 4, None, clock::at(1_000))
        .await;
    catalog
        .holding_at(
            "project_shared",
            &cy,
            5,
            Some(InProject::Member),
            clock::at(2_000),
        )
        .await;

    // when: what was laid before a moment between is forgotten
    let forgotten = catalog
        .forget_tombstones_laid_before(clock::at(3_000), 10)
        .await;

    // then: the project long disbanded and bo's leaving are forgotten
    assert_eq!(forgotten, 2);
    assert_eq!(
        catalog
            .forget_tombstones_laid_before(clock::at(3_000), 10)
            .await,
        0,
        "nothing is left to forget before then"
    );
    // and: nothing ada held in the project long disbanded is left to hand over, nor in the one lately
    assert_eq!(
        to_hand_over(catalog.uncommitted(), &ada).await,
        vec!["project_shared".to_owned()],
        "only the project still there, which cy is in"
    );
    // and: bo's leaving no longer guards against a word heard late
    catalog
        .holding("project_shared", &bo, 1, Some(InProject::Owner))
        .await;
    assert!(
        to_hand_over(catalog.uncommitted(), &ada).await.is_empty(),
        "an older word is taken in once nothing guards against it"
    );
    // and: grace's lately leaving still does
    catalog
        .holding("project_shared", &grace, 1, Some(InProject::Owner))
        .await;
    assert_eq!(
        catalog
            .forget_tombstones_laid_before(clock::at(9_000), 10)
            .await,
        2,
        "grace's leaving and the project lately disbanded are left, and cy back is no tombstone"
    );
}

pub async fn members_gone_long_ago_are_forgotten_no_more_than_asked_at_a_time(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: three members gone long ago
    for (seconds, account) in [(1_000, 1_000), (2_000, 2_000), (3_000, 3_000)] {
        catalog
            .holding_at(
                "project_shared",
                &an_account_signed_up_at(account),
                1,
                None,
                clock::at(seconds),
            )
            .await;
    }

    // expect: they are forgotten two at a time
    assert_eq!(
        catalog
            .forget_tombstones_laid_before(clock::at(9_000), 2)
            .await,
        2
    );
    assert_eq!(
        catalog
            .forget_tombstones_laid_before(clock::at(9_000), 2)
            .await,
        1
    );
}

async fn in_the_trash(catalog: &Committing<'_, impl AccountCatalog>, project: &str) -> bool {
    let mut transaction = catalog.begun().await;

    catalog
        .uncommitted()
        .is_in_the_trash(&mut transaction, project)
        .await
        .expect("asking should succeed")
}

pub async fn a_transaction_reads_the_trash_it_told_before_it_commits(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: the loom put in the trash in a transaction not yet finished
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .remember_trash(&mut transaction, "project_loom", Version::of(5), true)
        .await
        .expect("remembering should succeed");

    // when: the same transaction asks what is in the trash
    let loom = catalog
        .uncommitted()
        .is_in_the_trash(&mut transaction, "project_loom")
        .await
        .expect("asking should succeed");
    let quilt = catalog
        .uncommitted()
        .is_in_the_trash(&mut transaction, "project_quilt")
        .await
        .expect("asking should succeed");

    // then: it sees the loom it put there, as a listener holding the transaction must, and nothing else
    assert!(loom);
    assert!(!quilt);
}

pub async fn a_project_is_in_the_trash_once_told_so_and_out_once_restored(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // expect: a project is not in the trash at first
    assert!(!in_the_trash(catalog, "project_loom").await);

    // when: it is trashed
    catalog.trash("project_loom", 5, true).await;
    let trashed = in_the_trash(catalog, "project_loom").await;
    // and: then restored
    catalog.trash("project_loom", 6, false).await;

    // then: it was in the trash in between
    assert!(trashed);
    // and: it is out of it now
    assert!(!in_the_trash(catalog, "project_loom").await);
    // and: no other project is in the trash
    assert!(
        !in_the_trash(catalog, "project_quilt").await,
        "each project for itself"
    );
}

pub async fn an_older_trashing_heard_after_a_newer_restoring_changes_nothing(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a restored project
    catalog.trash("project_loom", 6, false).await;

    // when: an older trashing of it is heard
    catalog.trash("project_loom", 5, true).await;

    // then: it is not in the trash
    assert!(!in_the_trash(catalog, "project_loom").await);
}

pub async fn a_deleted_project_leaves_the_trash_and_a_late_trashing_brings_it_not_back(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: two trashed projects
    catalog.trash("project_loom", 5, true).await;
    catalog.trash("project_quilt", 5, true).await;

    // when: one of them is deleted
    catalog
        .forget_trash("project_loom", 7, clock::at(1_000))
        .await;

    // then: it is not in the trash
    assert!(!in_the_trash(catalog, "project_loom").await);
    // and: the other still is
    assert!(
        in_the_trash(catalog, "project_quilt").await,
        "each project for itself"
    );
    // when: an older trashing of the deleted one is heard late
    catalog.trash("project_loom", 6, true).await;
    // then: it is still not in the trash
    assert!(!in_the_trash(catalog, "project_loom").await);
}

pub async fn the_trash_of_projects_deleted_long_ago_is_forgotten_no_more_than_asked_at_a_time(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: three projects deleted long ago, one lately and one only in the trash
    for (project, seconds) in [
        ("project_loom", 1_000),
        ("project_quilt", 2_000),
        ("project_weft", 3_000),
        ("project_lately", 8_000),
    ] {
        catalog.forget_trash(project, 7, clock::at(seconds)).await;
    }
    catalog.trash("project_trashed", 5, true).await;

    // when: what was laid before a moment between is forgotten two at a time
    let first = catalog
        .forget_tombstones_laid_before(clock::at(5_000), 2)
        .await;
    let second = catalog
        .forget_tombstones_laid_before(clock::at(5_000), 2)
        .await;

    // then: the three deleted long ago are forgotten
    assert_eq!((first, second), (2, 1));
    // and: a trashing of one of them heard after that is taken in from its first version
    catalog.trash("project_loom", 1, true).await;
    assert!(
        in_the_trash(catalog, "project_loom").await,
        "nothing of it is left, not even the version it reached"
    );
    // and: the one deleted lately still guards against a late trashing
    catalog.trash("project_lately", 6, true).await;
    assert!(!in_the_trash(catalog, "project_lately").await);
    // and: the one only in the trash is kept
    assert!(in_the_trash(catalog, "project_trashed").await);
}

pub async fn a_trashing_in_a_dropped_transaction_leaves_nothing(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a project trashed in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .remember_trash(&mut transaction, "project_loom", Version::of(5), true)
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: it is not in the trash
    assert!(!in_the_trash(catalog, "project_loom").await);
}

pub async fn a_project_in_the_trash_is_nothing_to_hand_over(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: a project others are in that ada alone owns
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_shared", &grace, 2, Some(InProject::Member))
        .await;

    // when: it is put in the trash
    catalog.trash("project_shared", 4, true).await;
    // then: ada has nothing to hand over
    assert!(to_hand_over(catalog.uncommitted(), &ada).await.is_empty());
    // when: it is restored
    catalog.trash("project_shared", 5, false).await;
    // then: it is hers to hand over again
    assert_eq!(
        to_hand_over(catalog.uncommitted(), &ada).await,
        vec!["project_shared".to_owned()]
    );
}

pub async fn a_deleted_account_is_forgotten_whole_and_no_other(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: two accounts listed, both in a project, one its only owner
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    for summary in [
        a_summary(ada, "ada@example.com"),
        a_summary(grace, "grace@example.com"),
    ] {
        catalog
            .remember(&summary)
            .await
            .expect("remembering should succeed");
    }
    catalog
        .holding("project_shared", &ada, 1, Some(InProject::Owner))
        .await;
    catalog
        .holding("project_shared", &grace, 2, Some(InProject::Member))
        .await;

    // when: ada is forgotten
    catalog.forget(&ada).await;

    // then: only grace is listed
    assert_eq!(
        listed(catalog)
            .await
            .iter()
            .map(|summary| summary.id)
            .collect::<Vec<_>>(),
        vec![grace]
    );
    // and: ada holds nothing anywhere, so grace alone is in the project, with nothing to hand over
    assert!(to_hand_over(catalog.uncommitted(), &ada).await.is_empty());
    assert!(to_hand_over(catalog.uncommitted(), &grace).await.is_empty());
}

async fn share(catalog: &impl AccountCatalog, one: &AccountId, other: &AccountId) -> bool {
    catalog
        .share_a_project(one, other)
        .await
        .expect("asking should succeed")
}

pub async fn two_accounts_share_a_project_while_both_are_in_it_and_it_is_neither_disbanded_nor_in_the_trash(
    catalog: &Committing<'_, impl AccountCatalog>,
) {
    // given: ada and grace in one project, ada and hedy in one hedy left, ada and zed in one in the trash,
    // ada and bo in one disbanded, and kai in a project of her own
    let ada = an_account_signed_up_at(1_000);
    let grace = an_account_signed_up_at(2_000);
    let hedy = an_account_signed_up_at(3_000);
    let zed = an_account_signed_up_at(4_000);
    let bo = an_account_signed_up_at(5_000);
    let kai = an_account_signed_up_at(6_000);
    for (project, other) in [
        ("project_shared", &grace),
        ("project_left", &hedy),
        ("project_trashed", &zed),
        ("project_disbanded", &bo),
    ] {
        catalog
            .holding(project, &ada, 1, Some(InProject::Owner))
            .await;
        catalog
            .holding(project, other, 2, Some(InProject::Member))
            .await;
    }
    catalog.holding("project_left", &hedy, 3, None).await;
    catalog.trash("project_trashed", 1, true).await;
    catalog.disbanded("project_disbanded", 3).await;
    catalog
        .holding("project_of_kai", &kai, 1, Some(InProject::Owner))
        .await;
    let catalog = catalog.uncommitted();

    // expect: ada and grace share a project, either way round
    assert!(share(catalog, &ada, &grace).await);
    assert!(share(catalog, &grace, &ada).await);
    // and: ada shares none with whoever left, nor in the trash, nor disbanded, nor in no project of hers
    for other in [&hedy, &zed, &bo, &kai] {
        assert!(!share(catalog, &ada, other).await, "{other}");
    }
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!(
            $workbench,
            what_was_remembered_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!($workbench, a_remembered_account_is_listed_as_it_was);
        $crate::catalog_conformance_case!($workbench, an_empty_catalog_lists_nothing);
        $crate::catalog_conformance_case!($workbench, a_newer_summary_replaces_the_older);
        $crate::catalog_conformance_case!(
            $workbench,
            an_older_summary_arriving_late_changes_nothing
        );
        $crate::catalog_conformance_case!($workbench, the_newest_account_is_listed_first);
        $crate::catalog_conformance_case!(
            $workbench,
            a_page_holds_at_most_what_was_asked_and_the_next_goes_on_after_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            only_projects_others_are_in_that_the_account_alone_owns_are_to_hand_over
        );
        $crate::catalog_conformance_case!(
            $workbench,
            two_accounts_share_a_project_while_both_are_in_it_and_it_is_neither_disbanded_nor_in_the_trash
        );
        $crate::catalog_conformance_case!(
            $workbench,
            changes_heard_out_of_order_end_as_if_heard_in_order
        );
        $crate::catalog_conformance_case!($workbench, a_project_disbanded_is_nothing_to_hand_over);
        $crate::catalog_conformance_case!(
            $workbench,
            a_holding_in_a_dropped_transaction_was_never_heard
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_is_in_the_trash_once_told_so_and_out_once_restored
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_transaction_reads_the_trash_it_told_before_it_commits
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_older_trashing_heard_after_a_newer_restoring_changes_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_deleted_project_leaves_the_trash_and_a_late_trashing_brings_it_not_back
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_trash_of_projects_deleted_long_ago_is_forgotten_no_more_than_asked_at_a_time
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_trashing_in_a_dropped_transaction_leaves_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_in_the_trash_is_nothing_to_hand_over
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_deleted_account_is_forgotten_whole_and_no_other
        );
        $crate::catalog_conformance_case!(
            $workbench,
            projects_disbanded_and_members_gone_long_ago_are_forgotten_and_nothing_since
        );
        $crate::catalog_conformance_case!(
            $workbench,
            members_gone_long_ago_are_forgotten_no_more_than_asked_at_a_time
        );
    };
}
