use std::ops::Deref;

use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use invitations_core::{
    CatalogError, DeclineReason, InvitationCatalog, InvitationId, InvitationSummary,
    InvitationTokenDigest, Outcome, ProjectLink, Role, Scope,
};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: InvitationCatalog;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            catalog: self.store(),
            tombstones: self.tombstones(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    tombstones: &'a dyn Tombstones,
    transactions: &'a dyn Transactions,
}

impl<C: InvitationCatalog> Committing<'_, C> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub fn uncommitted(&self) -> &C {
        self.catalog
    }

    pub async fn remember(&self, summary: &InvitationSummary) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget(
        &self,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, invitation, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let done = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;

            Ok(done)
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

pub fn a_summary(id: InvitationId, to: &str) -> InvitationSummary {
    InvitationSummary {
        id,
        version: Version::of(1),
        to: EmailAddress::new(to).expect("a plain address"),
        digest: InvitationTokenDigest::kept(format!("digest of {id}")),
        scope: Scope::Instance,
        issued_by: Some(AccountId::from("account_grace")),
        issued_at: clock::at(1_000),
        until: clock::at(605_800),
        outcome: Outcome::Open,
        retire_after: clock::at(605_800),
        for_account: None,
    }
}

fn a_summary_into(project: &str, role: Role, id: InvitationId) -> InvitationSummary {
    InvitationSummary {
        scope: Scope::Project {
            project: ProjectLink::from(project),
            role,
        },
        ..a_summary(id, "grace@example.com")
    }
}

async fn in_project(
    catalog: &Committing<'_, impl InvitationCatalog>,
    project: &str,
    after: Option<&InvitationId>,
    at_most: usize,
) -> Vec<InvitationSummary> {
    catalog
        .in_project_after(&ProjectLink::from(project), after, at_most)
        .await
        .expect("listing should succeed")
}

pub async fn an_invitation_into_a_project_is_listed_with_that_project_alone(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an invitation to the instance and invitations into two projects
    let to_the_instance = a_summary(an_id_at(1_000), "ada@example.com");
    let into_the_loom = a_summary_into("project_loom", Role::Reader, an_id_at(2_000));
    let into_the_weft = a_summary_into("project_weft", Role::Owner, an_id_at(3_000));
    for summary in [&to_the_instance, &into_the_loom, &into_the_weft] {
        remembered(catalog, summary).await;
    }

    // then: the operators' list holds the instance's alone
    assert_eq!(
        listed(catalog).await,
        vec![to_the_instance],
        "the operators' list holds the instance's invitations, not those into projects"
    );
    // and: each project's holds its own
    assert_eq!(
        in_project(catalog, "project_loom", None, 100).await,
        vec![into_the_loom]
    );
    assert_eq!(
        in_project(catalog, "project_weft", None, 100).await,
        vec![into_the_weft]
    );
    // and: a project with none holds none
    assert!(
        in_project(catalog, "project_none", None, 100)
            .await
            .is_empty()
    );
}

pub async fn a_page_of_a_project_holds_at_most_what_was_asked_newest_first_and_goes_on_after_it(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: three open invitations into a project
    let ids: Vec<InvitationId> = (1..=3).map(|nth| an_id_at(nth * 1_000)).collect();
    for (id, role) in ids.iter().zip([Role::Owner, Role::Author, Role::Reader]) {
        remembered(catalog, &a_summary_into("project_loom", role, *id)).await;
    }
    // and: one taken up
    let mut taken_up = a_summary_into("project_loom", Role::Author, an_id_at(4_000));
    taken_up.outcome = Outcome::Accepted;
    remembered(catalog, &taken_up).await;

    // when: the project's first page and the next are asked for
    let first = in_project(catalog, "project_loom", None, 2).await;
    let rest = in_project(catalog, "project_loom", Some(&first[1].id), 2).await;

    // then: the first holds the two newest open
    assert_eq!(
        first.iter().map(|summary| summary.id).collect::<Vec<_>>(),
        vec![ids[2], ids[1]],
        "newest first, and one taken up no longer listed"
    );
    // and: the next the rest
    assert_eq!(
        rest.iter().map(|summary| summary.id).collect::<Vec<_>>(),
        vec![ids[0]]
    );
    // and: each tells the role it invites as
    assert_eq!(
        first[0].scope,
        Scope::Project {
            project: ProjectLink::from("project_loom"),
            role: Role::Reader
        },
        "the role it invites as reads back"
    );
}

fn an_id_at(seconds: i64) -> InvitationId {
    InvitationId::generate(clock::at(seconds))
}

fn declined() -> Outcome {
    Outcome::Declined(DeclineReason::AddressHasAccount)
}

async fn listed(catalog: &Committing<'_, impl InvitationCatalog>) -> Vec<InvitationSummary> {
    catalog
        .listed_after(None, 100)
        .await
        .expect("listing should succeed")
}

async fn remembered(catalog: &Committing<'_, impl InvitationCatalog>, summary: &InvitationSummary) {
    catalog
        .remember(summary)
        .await
        .expect("remembering should succeed");
}

pub async fn remembering_at_the_version_kept_writes_it_again(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a remembered invitation
    let summary = a_summary(an_id_at(1_000), "ada@example.com");
    remembered(catalog, &summary).await;

    // when: it is remembered again at the same version, as a rebuild writing it anew does
    let mended = InvitationSummary {
        until: clock::at(700_000),
        retire_after: clock::at(700_000),
        ..summary
    };
    remembered(catalog, &mended).await;

    // then: what was written again is listed
    assert_eq!(
        listed(catalog).await,
        vec![mended],
        "a rebuild mends what is kept at the same version"
    );
}

pub async fn every_invitation_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an invitation to the instance, one into a project and one taken up
    let kept = [
        a_summary(an_id_at(3_000), "ada@example.com"),
        a_summary_into("project_loom", Role::Reader, an_id_at(1_000)),
        InvitationSummary {
            outcome: Outcome::Accepted,
            ..a_summary(an_id_at(2_000), "grace@example.com")
        },
    ];
    for summary in &kept {
        remembered(catalog, summary).await;
    }
    let mut in_order: Vec<InvitationId> = kept.iter().map(|summary| summary.id).collect();
    in_order.sort_by_key(InvitationId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(catalog.count().await.expect("counting should succeed"), 3);
}

pub async fn a_remembered_invitation_is_listed_as_it_was(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a summary
    let summary = InvitationSummary {
        version: Version::of(3),
        issued_at: clock::at(1_700_000_000),
        until: clock::at(1_700_604_800),
        ..a_summary(an_id_at(1_000), "ada@example.com")
    };

    // when: it is remembered
    remembered(catalog, &summary).await;

    // then: it is listed as it was
    assert_eq!(listed(catalog).await, vec![summary]);
}

pub async fn an_invitation_made_for_an_account_picked_is_listed_as_made_for_it(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a summary of an invitation made for grace's account, picked by its name
    let summary = InvitationSummary {
        for_account: Some(AccountId::from("account_grace")),
        ..a_summary(an_id_at(1_000), "grace@example.com")
    };

    // when: it is remembered
    remembered(catalog, &summary).await;

    // then: it is listed as made for her account
    assert_eq!(listed(catalog).await, vec![summary]);
}

pub async fn an_invitation_is_found_by_the_digest_of_its_token_however_it_stands_until_forgotten(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an open and a declined invitation
    let open = a_summary(an_id_at(1_000), "ada@example.com");
    let declined = InvitationSummary {
        outcome: Outcome::Declined(DeclineReason::TurnedDown),
        ..a_summary(an_id_at(2_000), "grace@example.com")
    };
    for summary in [&open, &declined] {
        remembered(catalog, summary).await;
    }
    let with = |digest: &InvitationTokenDigest| {
        let digest = digest.clone();
        async move {
            catalog
                .with_digest(&digest)
                .await
                .expect("finding should succeed")
        }
    };

    // then: each is found by its token's digest
    assert_eq!(with(&open.digest).await, Some(open.clone()));
    assert_eq!(with(&declined.digest).await, Some(declined.clone()));
    // and: a digest nobody was issued finds none
    assert_eq!(
        with(&InvitationTokenDigest::kept(
            "a digest nobody was issued".to_owned()
        ))
        .await,
        None
    );
    // when: the open one is forgotten
    catalog
        .forget(&open.id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");
    // then: it is found no more
    assert_eq!(
        with(&open.digest).await,
        None,
        "a retired invitation is found no more"
    );
}

pub async fn an_empty_list_lists_nothing(catalog: &Committing<'_, impl InvitationCatalog>) {
    // expect: an empty list lists nothing
    assert!(listed(catalog).await.is_empty());
}

pub async fn a_newer_summary_replaces_the_older(catalog: &Committing<'_, impl InvitationCatalog>) {
    // given: a listed invitation
    let id = an_id_at(1_000);
    remembered(catalog, &a_summary(id, "ada@example.com")).await;
    let newer = InvitationSummary {
        version: Version::of(2),
        outcome: declined(),
        ..a_summary(id, "ada@example.com")
    };

    // when: a newer summary of it is remembered
    remembered(catalog, &newer).await;

    // then: the newer one is listed
    assert_eq!(
        listed(catalog).await,
        vec![newer],
        "a declined invitation stays listed and says why"
    );
}

pub async fn an_older_summary_arriving_late_changes_nothing(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an invitation taken up
    let id = an_id_at(1_000);
    let accepted = InvitationSummary {
        version: Version::of(2),
        outcome: Outcome::Accepted,
        ..a_summary(id, "ada@example.com")
    };
    remembered(catalog, &accepted).await;

    // when: its older summary arrives late
    remembered(catalog, &a_summary(id, "ada@example.com")).await;

    // then: nothing is listed
    assert!(
        listed(catalog).await.is_empty(),
        "an invitation taken up must not come back open because its issue was heard late"
    );
}

pub async fn an_invitation_taken_up_or_withdrawn_leaves_the_list(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an open, a declined, an accepted and a withdrawn invitation
    let open = a_summary(an_id_at(1_000), "ada@example.com");
    let declined = InvitationSummary {
        outcome: declined(),
        ..a_summary(an_id_at(2_000), "bob@example.com")
    };
    // when: each is remembered
    for summary in [
        open.clone(),
        declined.clone(),
        InvitationSummary {
            outcome: Outcome::Accepted,
            ..a_summary(an_id_at(3_000), "grace@example.com")
        },
        InvitationSummary {
            outcome: Outcome::Withdrawn,
            ..a_summary(an_id_at(4_000), "hedy@example.com")
        },
    ] {
        remembered(catalog, &summary).await;
    }

    // then: the open and the declined alone are listed, newest first
    assert_eq!(listed(catalog).await, vec![declined, open]);
}

pub async fn a_page_holds_at_most_what_was_asked_newest_first_and_the_next_goes_on_after_it(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: three open invitations
    for seconds in [1_000, 2_000, 3_000] {
        remembered(
            catalog,
            &a_summary(an_id_at(seconds), &format!("someone{seconds}@example.com")),
        )
        .await;
    }
    // and: one withdrawn
    remembered(
        catalog,
        &InvitationSummary {
            outcome: Outcome::Withdrawn,
            ..a_summary(an_id_at(2_500), "withdrawn@example.com")
        },
    )
    .await;

    // when: a page of two and the next are asked for
    let first = catalog
        .listed_after(None, 2)
        .await
        .expect("listing should succeed");
    let next = catalog
        .listed_after(Some(&first[1].id), 2)
        .await
        .expect("listing should succeed");

    // then: the first holds the two newest open
    let addresses = |page: &[InvitationSummary]| -> Vec<String> {
        page.iter().map(|summary| summary.to.to_string()).collect()
    };
    assert_eq!(
        addresses(&first),
        ["someone3000@example.com", "someone2000@example.com"],
        "what has left the list takes no room on a page"
    );
    // and: the next the oldest
    assert_eq!(addresses(&next), ["someone1000@example.com"]);
}

pub async fn what_is_past_its_moment_is_due_for_retiring_soonest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: invitations to retire after different moments
    let soonest = InvitationSummary {
        retire_after: clock::at(1_000),
        ..a_summary(an_id_at(3_000), "soonest@example.com")
    };
    let next = InvitationSummary {
        retire_after: clock::at(1_500),
        ..a_summary(an_id_at(1_000), "next@example.com")
    };
    let third = InvitationSummary {
        retire_after: clock::at(1_800),
        ..a_summary(an_id_at(2_000), "third@example.com")
    };
    let at_its_moment = InvitationSummary {
        retire_after: clock::at(2_000),
        ..a_summary(an_id_at(4_000), "now@example.com")
    };
    for summary in [&third, &soonest, &at_its_moment, &next] {
        remembered(catalog, summary).await;
    }

    // then: those past a moment are due soonest first, no more than asked
    assert_eq!(
        catalog
            .due_for_retiring(clock::at(2_000), 2)
            .await
            .expect("asking should succeed"),
        vec![soonest.id, next.id]
    );
    // and: one at its very moment is not due
    assert_eq!(
        catalog
            .due_for_retiring(clock::at(2_000), 10)
            .await
            .expect("asking should succeed"),
        vec![soonest.id, next.id, third.id],
        "one at its very moment is not due yet"
    );
}

pub async fn a_summary_heard_anew_is_due_when_its_newest_says(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a summary due early
    let id = an_id_at(1_000);
    remembered(
        catalog,
        &InvitationSummary {
            retire_after: clock::at(1_500),
            ..a_summary(id, "ada@example.com")
        },
    )
    .await;
    // when: a newer one due later is heard
    remembered(
        catalog,
        &InvitationSummary {
            version: Version::of(2),
            outcome: declined(),
            retire_after: clock::at(5_000),
            ..a_summary(id, "ada@example.com")
        },
    )
    .await;

    // then: it is not due
    assert!(
        catalog
            .due_for_retiring(clock::at(2_000), 10)
            .await
            .expect("asking should succeed")
            .is_empty(),
        "declined later, it is kept longer"
    );
}

pub async fn a_forgotten_invitation_leaves_the_list_and_the_others_stay(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: two listed invitations
    let gone = a_summary(an_id_at(1_000), "gone@example.com");
    let stays = a_summary(an_id_at(2_000), "stays@example.com");
    remembered(catalog, &gone).await;
    remembered(catalog, &stays).await;

    // when: one is forgotten
    catalog
        .forget(&gone.id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");
    // and: one never listed
    catalog
        .forget(&an_id_at(9_000), clock::at(5_000))
        .await
        .expect("forgetting what was never listed is harmless");

    // then: the other stays listed
    assert_eq!(listed(catalog).await, vec![stays]);
}

pub async fn a_forgotten_invitation_heard_of_late_is_not_remembered_again(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a forgotten invitation
    let gone = a_summary(an_id_at(1_000), "gone@example.com");
    remembered(catalog, &gone).await;
    catalog
        .forget(&gone.id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");

    // when: it is heard of late, and a newer summary too
    remembered(catalog, &gone).await;
    let newer = InvitationSummary {
        version: Version::of(gone.version.count() + 1),
        ..gone.clone()
    };
    remembered(catalog, &newer).await;

    // then: it is not listed
    assert!(
        listed(catalog).await.is_empty(),
        "a retired invitation brought back would be due for retiring again every round, for good"
    );
    // and: not due for retiring
    assert!(
        catalog
            .due_for_retiring(clock::at(1_000_000_000), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

pub async fn the_tombstone_of_an_invitation_is_forgotten_oldest_first_and_at_most_so_many(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: invitations forgotten at different moments
    let (older, newer, latest) = (
        a_summary(an_id_at(1_000), "older@example.com"),
        a_summary(an_id_at(2_000), "newer@example.com"),
        a_summary(an_id_at(3_000), "latest@example.com"),
    );
    for (summary, laid) in [(&newer, 6_000), (&older, 5_000), (&latest, 9_000)] {
        catalog
            .forget(&summary.id, clock::at(laid))
            .await
            .expect("forgetting should succeed");
    }

    // when: at most one tombstone laid before a moment is forgotten
    let forgotten = catalog
        .forget_tombstones_laid_before(clock::at(8_000), 1)
        .await
        .expect("forgetting tombstones should succeed");
    // and: each invitation is heard of late
    for summary in [&older, &newer, &latest] {
        remembered(catalog, summary).await;
    }

    // then: one tombstone is forgotten
    assert_eq!(forgotten, 1);
    // and: only the oldest one's invitation is remembered again
    assert_eq!(
        listed(catalog).await,
        vec![older],
        "only the oldest tombstone is gone, so only its invitation can be remembered again"
    );
}

async fn open_to(catalog: &Committing<'_, impl InvitationCatalog>, to: &str) -> Vec<InvitationId> {
    catalog
        .open_to(&EmailAddress::new(to).expect("a plain address"))
        .await
        .expect("asking for an address's invitations should succeed")
        .into_iter()
        .map(|summary| summary.id)
        .collect()
}

pub async fn the_open_invitations_to_an_address_are_told_newest_first_and_no_others(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: two open invitations to an address into projects
    let older = InvitationId::generate(clock::at(1_000));
    let newer = InvitationId::generate(clock::at(2_000));
    let elsewhere = InvitationId::generate(clock::at(3_000));
    remembered(catalog, &a_summary_into("project_b", Role::Reader, older)).await;
    remembered(catalog, &a_summary_into("project_a", Role::Author, newer)).await;
    // and: one to another address
    remembered(catalog, &a_summary(elsewhere, "hedy@example.com")).await;
    // and: settled ones to the first address
    for (seconds, outcome) in [
        (4_000, Outcome::Accepted),
        (5_000, Outcome::Withdrawn),
        (6_000, Outcome::Declined(DeclineReason::AddressHasAccount)),
    ] {
        remembered(
            catalog,
            &InvitationSummary {
                outcome,
                ..a_summary_into(
                    "project_a",
                    Role::Author,
                    InvitationId::generate(clock::at(seconds)),
                )
            },
        )
        .await;
    }

    // then: the first address is told its open ones newest first, however written
    assert_eq!(
        open_to(catalog, " Grace@Example.com ").await,
        vec![newer, older]
    );
    // and: the other its own
    assert_eq!(open_to(catalog, "hedy@example.com").await, vec![elsewhere]);
    // and: an address never invited none
    assert!(open_to(catalog, "nobody@example.com").await.is_empty());
}

async fn open_into(catalog: &Committing<'_, impl InvitationCatalog>, project: &str) -> Vec<String> {
    catalog
        .open_into(&ProjectLink::from(project))
        .await
        .expect("asking for a project's invitees should succeed")
        .iter()
        .map(|address| address.as_str().to_owned())
        .collect()
}

pub async fn the_addresses_invited_into_a_project_and_not_yet_answered_are_told_once_each(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: invitations into a project to two addresses, one of them twice
    let to = |address: &str, seconds: i64| InvitationSummary {
        to: EmailAddress::new(address).expect("a plain address"),
        ..a_summary_into("project_a", Role::Author, an_id_at(seconds))
    };
    remembered(catalog, &to("grace@example.com", 1_000)).await;
    remembered(catalog, &to("grace@example.com", 2_000)).await;
    remembered(catalog, &to("ada@example.com", 3_000)).await;
    // and: one taken up and one declined
    remembered(
        catalog,
        &InvitationSummary {
            outcome: Outcome::Accepted,
            ..to("hedy@example.com", 4_000)
        },
    )
    .await;
    remembered(
        catalog,
        &InvitationSummary {
            outcome: declined(),
            ..to("linus@example.com", 5_000)
        },
    )
    .await;
    // and: one into another project
    remembered(
        catalog,
        &InvitationSummary {
            to: EmailAddress::new("joan@example.com").expect("a plain address"),
            ..a_summary_into("project_b", Role::Reader, an_id_at(6_000))
        },
    )
    .await;
    // and: one to the instance
    remembered(catalog, &a_summary(an_id_at(7_000), "barbara@example.com")).await;

    // then: each address invited into the project and not yet answered is told once
    assert_eq!(
        open_into(catalog, "project_a").await,
        vec!["ada@example.com", "grace@example.com"]
    );
    // and: the other project's its own
    assert_eq!(
        open_into(catalog, "project_b").await,
        vec!["joan@example.com"]
    );
    // and: a project with none none
    assert!(open_into(catalog, "project_c").await.is_empty());
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: a listed invitation
    let kept = a_summary(an_id_at(1_000), "ada@example.com");
    remembered(catalog, &kept).await;
    // when: a transaction remembers and forgets
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .remember(
            &mut transaction,
            &a_summary(an_id_at(2_000), "grace@example.com"),
        )
        .await
        .expect("remembering should succeed");
    uncommitted
        .forget(&mut transaction, &kept.id, clock::at(3_000))
        .await
        .expect("forgetting should succeed");

    // and: it is dropped
    drop(transaction);

    // then: the list is as it was
    assert_eq!(listed(catalog).await, vec![kept]);
}

pub async fn tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand(
    catalog: &Committing<'_, impl InvitationCatalog>,
) {
    // given: an invitation's tombstone
    let gone = a_summary(an_id_at(1_000), "ada@example.com");
    catalog
        .forget(&gone.id, clock::at(2_000))
        .await
        .expect("forgetting should succeed");
    // when: a transaction forgets tombstones
    let mut transaction = catalog.begun().await;
    catalog
        .tombstones
        .forget_laid_before(&mut transaction, clock::at(9_000), 10)
        .await
        .expect("forgetting tombstones should succeed");

    // and: it is dropped and the invitation is heard of late
    drop(transaction);
    remembered(catalog, &gone).await;

    // then: the invitation is not listed
    assert!(listed(catalog).await.is_empty());
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::invitations_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::invitations_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!(
            $workbench,
            remembering_at_the_version_kept_writes_it_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            every_invitation_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand
        );
        $crate::catalog_conformance_case!($workbench, a_remembered_invitation_is_listed_as_it_was);
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_made_for_an_account_picked_is_listed_as_made_for_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_invitation_heard_of_late_is_not_remembered_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_tombstone_of_an_invitation_is_forgotten_oldest_first_and_at_most_so_many
        );
        $crate::catalog_conformance_case!($workbench, an_empty_list_lists_nothing);
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_is_found_by_the_digest_of_its_token_however_it_stands_until_forgotten
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_is_past_its_moment_is_due_for_retiring_soonest_first_and_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_invitation_leaves_the_list_and_the_others_stay
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_summary_heard_anew_is_due_when_its_newest_says
        );
        $crate::catalog_conformance_case!($workbench, a_newer_summary_replaces_the_older);
        $crate::catalog_conformance_case!(
            $workbench,
            an_older_summary_arriving_late_changes_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_taken_up_or_withdrawn_leaves_the_list
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_page_holds_at_most_what_was_asked_newest_first_and_the_next_goes_on_after_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_into_a_project_is_listed_with_that_project_alone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_page_of_a_project_holds_at_most_what_was_asked_newest_first_and_goes_on_after_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_open_invitations_to_an_address_are_told_newest_first_and_no_others
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_addresses_invited_into_a_project_and_not_yet_answered_are_told_once_each
        );
    };
}
