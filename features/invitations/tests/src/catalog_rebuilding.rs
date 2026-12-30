use std::sync::Arc;

use chores::Chore;
use clock::Clock;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use invitations_core::{
    InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest, Outcome, Scope,
};
use invitations_messaging::{
    CatalogueInvitationsListener, INVITATION_CATALOG, INVITATION_CATALOG_SHAPE,
    InvitationCatalogRebuild,
};
use messaging::Listener;
use rebuilds_support::{
    InMemoryRebuildRuns, RebuildRequestDTO, RebuildRuns, RebuildStores, Run, Standing, StartedBy,
};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

/// The feature with its invitation catalog rebuilt by the chore and the start listener of its project names' copy,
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
    let rebuilt = invitations_messaging::PROJECT_NAMES.rebuilt_with(
        "invitations",
        vec![Arc::new(InvitationCatalogRebuild::new(
            wired.invitations.clone(),
        ))],
        RebuildStores {
            runs: runs.clone(),
            transactions: Arc::new(InMemoryTransactions::new()),
            outbox: wired.outbox.clone(),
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
            INVITATION_CATALOG,
            &[CatalogueInvitationsListener::NAME],
            "invitations",
            INVITATION_CATALOG_SHAPE,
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

    async fn listed(&self) -> Vec<InvitationId> {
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
async fn a_rebuild_catalogues_every_invitation_and_forgets_what_has_no_stream() {
    // given: an invitation issued, whose catalog entry was never written
    let rebuilding = rebuilding();
    let issued = rebuilding
        .wired
        .invitations
        .invite_to_instance(&wiring::an_operator(), "ada@example.com")
        .await
        .expect("an operator may invite")
        .id;
    // and: an entry kept for an invitation nobody ever issued
    let stray = InvitationId::generate(clock::at(500));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    rebuilding
        .wired
        .catalog
        .remember(
            &mut transaction,
            &InvitationSummary {
                id: stray,
                version: Version::of(1),
                to: EmailAddress::new("grace@example.com").expect("a plain address"),
                digest: InvitationTokenDigest::kept(format!("digest of {stray}")),
                scope: Scope::Instance,
                for_account: None,
                issued_by: Some(AccountId::from("account_grace")),
                issued_at: clock::at(500),
                until: clock::at(1_800_000_000),
                outcome: Outcome::Open,
                retire_after: clock::at(1_800_000_000),
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the invitation catalog to be rebuilt
    rebuilding.rebuild_started().await;

    // when: the chore comes round
    rebuilding.chore.carry_out().await.expect("a round");

    // then: only the invitation issued is listed
    assert_eq!(rebuilding.listed().await, vec![issued]);
    // and: the rebuild is up to date
    let run = rebuilding
        .runs
        .run_of(INVITATION_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}

#[tokio::test]
async fn a_rebuild_of_the_invitation_catalog_asked_for_starts_through_the_one_start_listener() {
    // given: the invitation catalog rebuilt beside the copy of the project names
    let rebuilding = rebuilding();

    // when: an operator asks for the invitation catalog to be rebuilt
    rebuilding
        .start
        .handle(
            &RebuildRequestDTO {
                list: INVITATION_CATALOG.to_owned(),
                by: an_operator(),
                requested_at: rebuilding.wired.clock.now(),
            }
            .message(),
        )
        .await
        .expect("the request is taken");

    // then: the rebuild of the invitation catalog runs, started by the operator
    let run = rebuilding
        .runs
        .run_of(INVITATION_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::Running);
    assert_eq!(run.rebuild.started_by, an_operator());
}
