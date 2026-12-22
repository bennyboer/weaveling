use blocks_core::{
    AddressDigest, BlockCatalog, BlockId, BlockSummary, BlockedBy, BlockedFrom, BlockedSubject,
    KnownAccounts, KnownProjects, ProjectLink,
};
use eventsourcing::{AccountId, Version};
use time::{Duration, OffsetDateTime};
use transacting::{Transaction, Transactions};

/// Where the conformance cases run: the catalogs on one backend, and its transactions.
#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: BlockCatalog;
    type Projects: KnownProjects;
    type Accounts: KnownAccounts;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn projects(&self) -> &Self::Projects;

    fn accounts(&self) -> &Self::Accounts;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Catalog, Self::Projects> {
        Committing {
            catalog: self.catalog(),
            projects: self.projects(),
            transactions: self.transactions(),
        }
    }

    fn accounts_committing(&self) -> Accounting<'_, Self::Accounts> {
        Accounting {
            accounts: self.accounts(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// Both catalogs, each write committed in a transaction of its own unless a case hands one over.
pub struct Committing<'a, C, P> {
    pub catalog: &'a C,
    pub projects: &'a P,
    transactions: &'a dyn Transactions,
}

/// The accounts' addresses known, each write committed in a transaction of its own unless a case hands one over.
pub struct Accounting<'a, A> {
    pub accounts: &'a A,
    transactions: &'a dyn Transactions,
}

impl<A: KnownAccounts> Accounting<'_, A> {
    pub async fn remember(&self, account: &str, address: &str) {
        let mut transaction = self
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        self.accounts
            .remember(
                &mut transaction,
                &AccountId::from(account),
                &AddressDigest::kept(address.to_owned()),
            )
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn forget(&self, account: &str, at: OffsetDateTime) -> Option<String> {
        let mut transaction = self
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        let forgotten = self
            .accounts
            .forget(&mut transaction, &AccountId::from(account), at)
            .await
            .expect("forgetting should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");

        forgotten.map(|address| address.as_str().to_owned())
    }

    pub async fn forget_tombstones_laid_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        let mut transaction = self
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        let forgotten = self
            .accounts
            .forget_tombstones_laid_before(&mut transaction, before, at_most)
            .await
            .expect("forgetting should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");

        forgotten
    }

    pub async fn at(&self, address: &str) -> Option<String> {
        self.accounts
            .account_at(None, &AddressDigest::kept(address.to_owned()))
            .await
            .expect("asking should succeed")
            .map(|account| account.as_str().to_owned())
    }
}

pub async fn an_account_address_names_the_account_and_no_other_address_does(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address and bo's remembered
    known.remember("account_ada", "digest_ada").await;
    known.remember("account_bo", "digest_bo").await;

    // expect: each address names its account, and an address of nobody names none
    assert_eq!(known.at("digest_ada").await.as_deref(), Some("account_ada"));
    assert_eq!(known.at("digest_bo").await.as_deref(), Some("account_bo"));
    assert_eq!(known.at("digest_lena").await, None);
}

pub async fn an_account_remembered_again_keeps_its_address(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address remembered
    known.remember("account_ada", "digest_ada").await;

    // when: ada is heard again with another
    known.remember("account_ada", "digest_other").await;

    // then: her address still names her, and the other none
    assert_eq!(known.at("digest_ada").await.as_deref(), Some("account_ada"));
    assert_eq!(known.at("digest_other").await, None);
}

pub async fn an_address_two_accounts_are_known_at_names_neither_until_one_is_forgotten(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada and bo remembered at lena's address, as ada's deletion is not heard yet
    known.remember("account_ada", "digest_lena").await;
    known.remember("account_bo", "digest_lena").await;
    assert_eq!(
        known.at("digest_lena").await,
        None,
        "which of the two the address is, is not known yet"
    );

    // when: ada is forgotten, twice
    let forgotten = known.forget("account_ada", day(1)).await;
    let forgotten_again = known.forget("account_ada", day(1)).await;

    // then: the address forgotten is told once, and it names bo
    assert_eq!(forgotten.as_deref(), Some("digest_lena"));
    assert_eq!(forgotten_again, None);
    assert_eq!(known.at("digest_lena").await.as_deref(), Some("account_bo"));
}

pub async fn an_account_forgotten_is_at_its_address_no_more(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address and bo's remembered
    known.remember("account_ada", "digest_ada").await;
    known.remember("account_bo", "digest_bo").await;

    // when: ada is forgotten
    known.forget("account_ada", day(1)).await;

    // then: her address names nobody, and bo's still names him
    assert_eq!(known.at("digest_ada").await, None);
    assert_eq!(known.at("digest_bo").await.as_deref(), Some("account_bo"));
}

pub async fn an_account_forgotten_is_not_remembered_again_by_a_sign_up_heard_late(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address remembered, then forgotten as she is deleted
    known.remember("account_ada", "digest_ada").await;
    known.forget("account_ada", day(1)).await;

    // when: her sign-up is heard again, late
    known.remember("account_ada", "digest_ada").await;

    // then: her address names nobody
    assert_eq!(
        known.at("digest_ada").await,
        None,
        "a deleted account kept by its address would have every block by that address made as it"
    );
}

pub async fn account_tombstones_are_forgotten_oldest_first_and_no_more_than_asked(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: three accounts forgotten on three days
    for (account, laid) in [("account_ada", 2), ("account_bo", 1), ("account_cy", 3)] {
        known.forget(account, day(laid)).await;
    }

    // when: one tombstone laid before the third day is forgotten, then all of them
    let first = known.forget_tombstones_laid_before(day(3), 1).await;
    let rest = known.forget_tombstones_laid_before(day(3), 10).await;

    // then: bo's went first, then ada's, and cy's stays
    assert_eq!((first, rest), (1, 1));
    known.remember("account_bo", "digest_bo").await;
    known.remember("account_cy", "digest_cy").await;
    assert_eq!(
        known.at("digest_bo").await.as_deref(),
        Some("account_bo"),
        "a tombstone forgotten no longer keeps the account out"
    );
    assert_eq!(known.at("digest_cy").await, None);
}

pub async fn an_account_remembered_in_a_transaction_that_is_dropped_is_not_known(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address remembered in a transaction that is dropped
    let mut transaction = known
        .transactions
        .begin()
        .await
        .expect("beginning should succeed");
    known
        .accounts
        .remember(
            &mut transaction,
            &AccountId::from("account_ada"),
            &AddressDigest::kept("digest_ada".to_owned()),
        )
        .await
        .expect("remembering should succeed");
    drop(transaction);

    // expect: her address names nobody
    assert_eq!(known.at("digest_ada").await, None);
}

pub async fn an_account_remembered_in_a_transaction_is_known_to_it_before_it_commits(
    known: &Accounting<'_, impl KnownAccounts>,
) {
    // given: ada's address remembered in a transaction not yet finished
    let mut transaction = known
        .transactions
        .begin()
        .await
        .expect("beginning should succeed");
    known
        .accounts
        .remember(
            &mut transaction,
            &AccountId::from("account_ada"),
            &AddressDigest::kept("digest_ada".to_owned()),
        )
        .await
        .expect("remembering should succeed");

    // when: the same transaction asks whose the addresses are
    let ada = known
        .accounts
        .account_at(
            Some(&mut transaction),
            &AddressDigest::kept("digest_ada".to_owned()),
        )
        .await
        .expect("asking should succeed");
    let nobody = known
        .accounts
        .account_at(
            Some(&mut transaction),
            &AddressDigest::kept("digest_bo".to_owned()),
        )
        .await
        .expect("asking should succeed");

    // then: hers names her, as a listener holding the transaction must see, and another nobody
    assert_eq!(ada, Some(AccountId::from("account_ada")));
    assert_eq!(nobody, None);
}

impl<C: BlockCatalog, P: KnownProjects> Committing<'_, C, P> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub async fn remember(&self, summary: &BlockSummary) {
        let mut transaction = self.begun().await;
        self.catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn forget(&self, block: &BlockId) {
        let mut transaction = self.begun().await;
        self.catalog
            .forget(&mut transaction, block)
            .await
            .expect("forgetting should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn lifted(&self, block: &BlockId, at: OffsetDateTime) {
        let mut transaction = self.begun().await;
        self.catalog
            .remember_lifted(&mut transaction, block, at)
            .await
            .expect("remembering a lift should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn blocked_again(&self, block: &BlockId) {
        let mut transaction = self.begun().await;
        self.catalog
            .forget_lifted(&mut transaction, block)
            .await
            .expect("forgetting a lift should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn lifted_before(&self, before: OffsetDateTime, at_most: usize) -> Vec<BlockId> {
        self.catalog
            .lifted_before(before, at_most)
            .await
            .expect("asking should succeed")
    }

    pub async fn name(&self, project: &str, name: &str, version: u64) {
        let mut transaction = self.begun().await;
        self.projects
            .remember(
                &mut transaction,
                &ProjectLink::from(project),
                name,
                Version::of(version),
            )
            .await
            .expect("remembering should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn lay_tombstone(&self, project: &str, at: OffsetDateTime) {
        let mut transaction = self.begun().await;
        self.projects
            .lay_tombstone(&mut transaction, &ProjectLink::from(project), at)
            .await
            .expect("laying a tombstone should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");
    }

    pub async fn forget_tombstones_laid_before(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        let mut transaction = self.begun().await;
        let forgotten = self
            .projects
            .forget_tombstones_laid_before(&mut transaction, before, at_most)
            .await
            .expect("forgetting should succeed");
        transaction
            .finish()
            .await
            .expect("committing should succeed");

        forgotten
    }

    pub async fn named(&self, project: &str) -> Option<String> {
        self.projects
            .named(None, &ProjectLink::from(project))
            .await
            .expect("the name is read")
    }

    pub async fn has_tombstone(&self, project: &str) -> bool {
        self.projects
            .has_tombstone(None, &ProjectLink::from(project))
            .await
            .expect("the tombstone is looked for")
    }

    pub async fn of(&self, by: &BlockedBy) -> Vec<BlockId> {
        self.catalog
            .of(None, by)
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.id)
            .collect()
    }
}

fn ada() -> BlockedBy {
    BlockedBy::Account(AccountId::from("account_ada"))
}

fn grace() -> BlockedBy {
    BlockedBy::Account(AccountId::from("account_grace"))
}

fn lena() -> BlockedBy {
    BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned()))
}

fn project(id: &str) -> BlockedSubject {
    BlockedSubject::Project(ProjectLink::from(id))
}

/// A block made at the given second, so blocks made later sort after it.
fn a_block(at: i64, by: BlockedBy, subject: BlockedSubject) -> BlockSummary {
    BlockSummary {
        id: BlockId::generate(clock::at(at)),
        by,
        subject,
        from: BlockedFrom::Inviting,
    }
}

fn day(day: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::days(day)
}

pub async fn the_blocks_remembered_are_listed_for_their_blocker_each_whole_oldest_first(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: ada keeping out the loom and the shed, and lena the loom, by her address
    let later = a_block(2_000, ada(), project("project_shed"));
    let earlier = a_block(1_000, ada(), project("project_loom"));
    let lenas = a_block(1_500, lena(), project("project_loom"));
    for block in [&later, &earlier, &lenas] {
        catalog.remember(block).await;
    }

    // expect: ada's are listed whole, the oldest first
    assert_eq!(
        catalog
            .catalog
            .of(None, &ada())
            .await
            .expect("listing should succeed"),
        vec![earlier, later]
    );
    // and: lena's by her address alone
    assert_eq!(catalog.of(&lena()).await, vec![lenas.id]);
    // and: grace has none
    assert!(catalog.of(&grace()).await.is_empty());
}

pub async fn mail_from_the_instance_blocked_is_listed_whole_beside_the_projects(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: lena blocking the loom from inviting her, and mail from the instance, by her address
    let the_loom = a_block(1_000, lena(), project("project_loom"));
    let no_mail = BlockSummary {
        subject: BlockedSubject::Instance,
        from: BlockedFrom::Mailing,
        ..a_block(2_000, lena(), project("project_shed"))
    };
    for block in [&the_loom, &no_mail] {
        catalog.remember(block).await;
    }

    // expect: both are listed whole, the instance from mailing as it was remembered
    assert_eq!(
        catalog
            .catalog
            .of(None, &lena())
            .await
            .expect("listing should succeed"),
        vec![the_loom, no_mail]
    );
}

pub async fn blocks_lifted_before_a_moment_are_due_longest_lifted_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: three blocks lifted on three days, and the newest lifted again later still
    let blocks: Vec<BlockId> = (1..=3).map(|at| BlockId::generate(clock::at(at))).collect();
    for (block, lifted_on) in blocks.iter().zip([3, 1, 2]) {
        catalog.lifted(block, day(lifted_on)).await;
    }
    catalog.lifted(&blocks[0], day(9)).await;

    // expect: those lifted before the fifth day are due, longest lifted first, no more than asked
    assert_eq!(
        catalog.lifted_before(day(5), 10).await,
        vec![blocks[1], blocks[2]]
    );
    assert_eq!(catalog.lifted_before(day(5), 1).await, vec![blocks[1]]);
    // and: lifted again, a block is due from its last lift
    assert_eq!(catalog.lifted_before(day(10), 10).await.len(), 3);
}

pub async fn a_block_blocked_again_is_due_no_more(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: two blocks lifted
    let again = BlockId::generate(clock::at(1));
    let still = BlockId::generate(clock::at(2));
    for block in [&again, &still] {
        catalog.lifted(block, day(1)).await;
    }

    // when: one is blocked again
    catalog.blocked_again(&again).await;

    // then: only the other is due
    assert_eq!(catalog.lifted_before(day(5), 10).await, vec![still]);
}

pub async fn a_lift_remembered_in_a_transaction_that_is_dropped_is_not_due(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: a lift remembered in a transaction that is dropped
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .remember_lifted(&mut transaction, &BlockId::generate(clock::at(1)), day(1))
        .await
        .expect("remembering a lift should succeed");
    drop(transaction);

    // expect: nothing is due
    assert!(catalog.lifted_before(day(5), 10).await.is_empty());
}

pub async fn a_block_remembered_again_is_listed_once_and_one_forgotten_no_more(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: ada keeping the loom out, remembered twice
    let block = a_block(1_000, ada(), project("project_loom"));
    catalog.remember(&block).await;
    catalog.remember(&block).await;

    // then: it is listed once
    assert_eq!(catalog.of(&ada()).await, vec![block.id]);
    // when: it is forgotten
    catalog.forget(&block.id).await;

    // then: it is listed no more
    assert!(catalog.of(&ada()).await.is_empty());
}

pub async fn the_blocks_of_a_blocker_or_against_a_subject_are_read_page_by_page(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: ada keeping out three projects, and grace one of them
    let adas: Vec<BlockSummary> = (1..=3)
        .map(|each| a_block(each * 1_000, ada(), project(&format!("project_{each}"))))
        .collect();
    let graces = a_block(500, grace(), project("project_2"));
    for block in adas.iter().chain([&graces]) {
        catalog.remember(block).await;
    }

    // expect: ada's are read two at a time, by their ids, after the one given
    let first = catalog
        .catalog
        .of_after(&ada(), None, 2)
        .await
        .expect("reading should succeed");
    assert_eq!(
        first.iter().map(|block| block.id).collect::<Vec<_>>(),
        vec![adas[0].id, adas[1].id]
    );
    let rest = catalog
        .catalog
        .of_after(&ada(), Some(&adas[1].id), 2)
        .await
        .expect("reading should succeed");
    assert_eq!(
        rest.iter().map(|block| block.id).collect::<Vec<_>>(),
        vec![adas[2].id]
    );
    // and: those against the second project are grace's and ada's, by their ids
    let against = catalog
        .catalog
        .against_after(&project("project_2"), None, 10)
        .await
        .expect("reading should succeed");
    assert_eq!(
        against.iter().map(|block| block.id).collect::<Vec<_>>(),
        vec![graces.id, adas[1].id]
    );
}

pub async fn a_block_remembered_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: ada keeping the loom out
    let kept = a_block(1_000, ada(), project("project_loom"));
    catalog.remember(&kept).await;

    // when: in a transaction that is dropped, it is forgotten and another remembered
    {
        let mut transaction = catalog.begun().await;
        catalog
            .catalog
            .forget(&mut transaction, &kept.id)
            .await
            .expect("forgetting should succeed");
        catalog
            .catalog
            .remember(
                &mut transaction,
                &a_block(2_000, ada(), project("project_shed")),
            )
            .await
            .expect("remembering should succeed");
    }

    // then: what was kept is all there is
    assert_eq!(catalog.of(&ada()).await, vec![kept.id]);
}

pub async fn a_project_is_named_by_its_newest_name_and_an_older_one_heard_late_changes_nothing(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the loom named in its first version
    catalog.name("project_loom", "The Loom", 1).await;

    // when: it is renamed in its third, and a name of its second is heard late
    catalog.name("project_loom", "The Great Loom", 3).await;
    catalog.name("project_loom", "The Small Loom", 2).await;

    // then: it is named by the newest
    assert_eq!(
        catalog.named("project_loom").await.as_deref(),
        Some("The Great Loom")
    );
    // and: a project never heard of is not named
    assert_eq!(catalog.named("project_nowhere").await, None);
}

pub async fn a_project_deleted_is_named_no_more_even_by_a_name_heard_late(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the loom known, then deleted
    catalog.name("project_loom", "The Loom", 1).await;
    catalog.lay_tombstone("project_loom", day(1)).await;

    // when: a newer name is heard late
    catalog.name("project_loom", "The Great Loom", 9).await;

    // then: it is not named
    assert_eq!(catalog.named("project_loom").await, None);
}

pub async fn only_a_project_deleted_has_a_tombstone_until_it_is_forgotten(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the loom and the shed known, the shed deleted
    catalog.name("project_loom", "The Loom", 1).await;
    catalog.name("project_shed", "The Shed", 1).await;
    catalog.lay_tombstone("project_shed", day(1)).await;

    // expect: the shed alone has a tombstone, and a project never heard of none
    assert!(!catalog.has_tombstone("project_loom").await);
    assert!(catalog.has_tombstone("project_shed").await);
    assert!(!catalog.has_tombstone("project_mill").await);

    // when: the shed's tombstone is forgotten
    catalog.forget_tombstones_laid_before(day(2), 10).await;

    // then: it has none
    assert!(!catalog.has_tombstone("project_shed").await);
}

pub async fn the_names_asked_for_at_once_are_those_of_the_projects_known_and_not_deleted(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the loom and the shed known, the shed deleted
    catalog.name("project_loom", "The Loom", 1).await;
    catalog.name("project_shed", "The Shed", 1).await;
    catalog.lay_tombstone("project_shed", day(1)).await;

    // when: the names of the loom, the shed and one never heard of are asked for at once
    let names = catalog
        .projects
        .names_of(&[
            ProjectLink::from("project_loom"),
            ProjectLink::from("project_shed"),
            ProjectLink::from("project_nowhere"),
        ])
        .await
        .expect("the names are read");

    // then: only the loom is named
    assert_eq!(names.len(), 1);
    assert_eq!(
        names
            .get(&ProjectLink::from("project_loom"))
            .map(String::as_str),
        Some("The Loom")
    );
}

pub async fn tombstones_are_forgotten_no_more_than_asked_the_oldest_first(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the shed deleted on the second day and the loom on the first, laid again on the third
    catalog.lay_tombstone("project_shed", day(2)).await;
    catalog.lay_tombstone("project_loom", day(1)).await;
    catalog.lay_tombstone("project_loom", day(3)).await;

    // expect: none is forgotten of those laid before the first day
    assert_eq!(catalog.forget_tombstones_laid_before(day(1), 10).await, 0);
    // and: of those laid before the third day, one at most is forgotten, the loom's, laid first
    assert_eq!(catalog.forget_tombstones_laid_before(day(3), 1).await, 1);
    // and: then only the shed's is left
    assert_eq!(catalog.forget_tombstones_laid_before(day(3), 10).await, 1);
    // and: a project whose tombstone is forgotten may be named again
    catalog.name("project_loom", "The Loom Again", 9).await;
    assert_eq!(
        catalog.named("project_loom").await.as_deref(),
        Some("The Loom Again")
    );
}

pub async fn a_name_remembered_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: the loom known
    catalog.name("project_loom", "The Loom", 1).await;

    // when: a newer name is remembered in a transaction that is dropped
    {
        let mut transaction = catalog.begun().await;
        catalog
            .projects
            .remember(
                &mut transaction,
                &ProjectLink::from("project_loom"),
                "The Great Loom",
                Version::of(2),
            )
            .await
            .expect("the name is remembered");
    }

    // then: the name kept is the one before
    assert_eq!(
        catalog.named("project_loom").await.as_deref(),
        Some("The Loom")
    );
}

pub async fn a_transaction_reads_the_blocks_and_names_it_wrote_before_it_commits(
    catalog: &Committing<'_, impl BlockCatalog, impl KnownProjects>,
) {
    // given: ada keeping the loom out, and the loom named, in a transaction not yet finished
    let kept = a_block(1_000, ada(), project("project_loom"));
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .remember(&mut transaction, &kept)
        .await
        .expect("remembering should succeed");
    catalog
        .projects
        .remember(
            &mut transaction,
            &ProjectLink::from("project_loom"),
            "The Loom",
            Version::of(1),
        )
        .await
        .expect("the name is remembered");

    // when: the same transaction reads them back
    let blocks = catalog
        .catalog
        .of(Some(&mut transaction), &ada())
        .await
        .expect("reading should succeed");
    let name = catalog
        .projects
        .named(Some(&mut transaction), &ProjectLink::from("project_loom"))
        .await
        .expect("reading should succeed");

    // then: it sees what it wrote, as a listener holding the transaction must
    assert_eq!(blocks, vec![kept]);
    assert_eq!(name.as_deref(), Some("The Loom"));
    // and: a project it never named has no name
    assert_eq!(
        catalog
            .projects
            .named(Some(&mut transaction), &ProjectLink::from("project_shed"))
            .await
            .expect("reading should succeed"),
        None
    );
}

#[doc(hidden)]
#[macro_export]
macro_rules! accounts_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.accounts_committing()).await;
            bench.cleanup().await;
        }
    };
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
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_address_names_the_account_and_no_other_address_does
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_remembered_again_keeps_its_address
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_address_two_accounts_are_known_at_names_neither_until_one_is_forgotten
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_forgotten_is_at_its_address_no_more
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_forgotten_is_not_remembered_again_by_a_sign_up_heard_late
        );
        $crate::accounts_conformance_case!(
            $workbench,
            account_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_remembered_in_a_transaction_that_is_dropped_is_not_known
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_blocks_remembered_are_listed_for_their_blocker_each_whole_oldest_first
        );
        $crate::catalog_conformance_case!(
            $workbench,
            mail_from_the_instance_blocked_is_listed_whole_beside_the_projects
        );
        $crate::catalog_conformance_case!(
            $workbench,
            blocks_lifted_before_a_moment_are_due_longest_lifted_first_and_no_more_than_asked
        );
        $crate::catalog_conformance_case!($workbench, a_block_blocked_again_is_due_no_more);
        $crate::catalog_conformance_case!(
            $workbench,
            a_lift_remembered_in_a_transaction_that_is_dropped_is_not_due
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_block_remembered_again_is_listed_once_and_one_forgotten_no_more
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_blocks_of_a_blocker_or_against_a_subject_are_read_page_by_page
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_block_remembered_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_is_named_by_its_newest_name_and_an_older_one_heard_late_changes_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_deleted_is_named_no_more_even_by_a_name_heard_late
        );
        $crate::catalog_conformance_case!(
            $workbench,
            only_a_project_deleted_has_a_tombstone_until_it_is_forgotten
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_names_asked_for_at_once_are_those_of_the_projects_known_and_not_deleted
        );
        $crate::catalog_conformance_case!(
            $workbench,
            tombstones_are_forgotten_no_more_than_asked_the_oldest_first
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_name_remembered_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::accounts_conformance_case!(
            $workbench,
            an_account_remembered_in_a_transaction_is_known_to_it_before_it_commits
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_transaction_reads_the_blocks_and_names_it_wrote_before_it_commits
        );
    };
}
