use std::collections::BTreeMap;
use std::sync::Arc;

use accounts_core::{
    AccountCatalog, AccountId, AccountName, AccountSummary, EmailAddress, Tombstones,
};
use accounts_messaging::{
    ACCOUNT_CATALOG, ACCOUNT_CATALOG_SHAPE, AccountCatalogRebuild, CatalogueAccountsListener,
};
use chores::Chore;
use clock::Clock;
use eventsourcing::Version;
use inbox::KeptHandler;
use messaging::Listener;
use rebuilds_support::{
    InMemoryRebuildRuns, RebuildRequestDTO, RebuildRuns, RebuildStores, Run, Standing, StartedBy,
};
use speech::Language;

use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::{HER_PASSWORD, Wired};

/// The feature with its list of accounts rebuilt by the chore and the start listener of its copy of the trash,
/// as the feature wires them.
struct Rebuilding {
    wired: Wired,
    runs: Arc<InMemoryRebuildRuns>,
    chore: Arc<dyn Chore>,
    start: Arc<dyn Listener>,
}

fn rebuilding() -> Rebuilding {
    let wired = wiring::a_workbench();
    let runs = Arc::new(InMemoryRebuildRuns::new());
    let rebuilt = accounts_messaging::PROJECT_TRASH.rebuilt_with(
        "accounts",
        vec![Arc::new(AccountCatalogRebuild::new(wired.accounts.clone()))],
        RebuildStores {
            runs: runs.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            outbox: wired.told.clone(),
            clock: wired.clock.clone(),
        },
    );

    Rebuilding {
        wired,
        runs,
        chore: Arc::new(rebuilt.chore),
        start: Arc::new(rebuilt.start),
    }
}

fn an_operator() -> StartedBy {
    StartedBy::Operator {
        account: "account_1".to_owned(),
    }
}

impl Rebuilding {
    async fn rebuild_started(&self) {
        let mut run = Run::never(
            ACCOUNT_CATALOG,
            &[CatalogueAccountsListener::NAME],
            "accounts",
            ACCOUNT_CATALOG_SHAPE,
        );
        run.start(an_operator(), 0, self.wired.clock.now());
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            self.runs
                .keep(&mut transaction, &run, None)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }

    async fn listed(&self) -> Vec<AccountId> {
        self.wired
            .catalog
            .listed_after(None, 100)
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.id)
            .collect()
    }
}

#[tokio::test]
async fn a_rebuild_lists_every_account_and_forgets_what_has_no_stream() {
    // given: an account signed up, whose entry in the list was never written
    let rebuilding = rebuilding();
    rebuilding
        .wired
        .accounts
        .sign_up("ada@example.com", "Ada", HER_PASSWORD, Language::English)
        .await
        .expect("signing up should succeed");
    assert!(rebuilding.listed().await.is_empty());
    // and: an entry kept for an account that never signed up
    let stray = AccountId::generate(clock::at(500));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    rebuilding
        .wired
        .catalog
        .remember(
            &mut transaction,
            &AccountSummary {
                id: stray,
                version: Version::of(1),
                name: AccountName::new("Grace").expect("a plain name"),
                email: EmailAddress::new("grace@example.com").expect("a plain address"),
                verified: false,
                operator: false,
                signed_up_at: clock::at(500),
                locks: BTreeMap::new(),
                second_factor: false,
                deletion: None,
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the list of accounts to be rebuilt
    rebuilding.rebuild_started().await;

    // when: the chore comes round
    rebuilding.chore.carry_out().await.expect("a round");

    // then: only the account signed up is listed
    let listed = rebuilding.listed().await;
    assert_eq!(listed.len(), 1);
    assert_ne!(listed[0], stray);
    // and: the rebuild is up to date
    let run = rebuilding
        .runs
        .run_of(ACCOUNT_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}

#[tokio::test]
async fn a_rebuild_of_the_list_of_accounts_asked_for_starts_through_the_one_start_listener() {
    // given: the list of accounts rebuilt beside the copy of the trash
    let rebuilding = rebuilding();

    // when: an operator asks for the list of accounts to be rebuilt
    rebuilding
        .start
        .handle(
            &RebuildRequestDTO {
                list: ACCOUNT_CATALOG.to_owned(),
                by: an_operator(),
                requested_at: rebuilding.wired.clock.now(),
            }
            .message(),
        )
        .await
        .expect("the request is taken");

    // then: the rebuild of the list of accounts runs, started by the operator
    let run = rebuilding
        .runs
        .run_of(ACCOUNT_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::Running);
    assert_eq!(run.rebuild.started_by, an_operator());
}

#[tokio::test]
async fn an_account_forgotten_with_its_tombstone_is_not_listed_again_by_a_rebuild() {
    // given: an account signed up and listed by a rebuild
    let rebuilding = rebuilding();
    rebuilding
        .wired
        .accounts
        .sign_up("ada@example.com", "Ada", HER_PASSWORD, Language::English)
        .await
        .expect("signing up should succeed");
    rebuilding.rebuild_started().await;
    rebuilding.chore.carry_out().await.expect("a round");
    let ada = rebuilding.listed().await[0];
    // and: forgotten since, with its tombstone laid, as when it was gone after the rebuild read it
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    rebuilding
        .wired
        .tombstones
        .lay(
            &mut transaction,
            "account",
            &ada.to_string(),
            clock::at(2_000),
        )
        .await
        .expect("laying should succeed");
    rebuilding
        .wired
        .catalog
        .forget(&mut transaction, &ada)
        .await
        .expect("forgetting should succeed");
    transaction.finish().await.expect("finishing");

    // when: the list is rebuilt again
    rebuilding.rebuild_started_again().await;
    rebuilding.chore.carry_out().await.expect("a round");

    // then: the account stays out of the list
    assert!(rebuilding.listed().await.is_empty());
}

impl Rebuilding {
    async fn rebuild_started_again(&self) {
        let mut run = self
            .runs
            .run_of(ACCOUNT_CATALOG)
            .await
            .expect("reading")
            .expect("a run");
        let kept_at = Some(run.rebuild.changes);
        run.start(an_operator(), 0, self.wired.clock.now());
        run.count_change(self.wired.clock.now());
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            self.runs
                .keep(&mut transaction, &run, kept_at)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }
}
