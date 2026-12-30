use std::sync::Arc;

use authorizing::AllowingEverything;
use chores::Chore;
use clock::{Clock, FixedClock};
use eventsourcing::{AccountId, InMemoryEventStore, Version};
use inbox::KeptHandler;
use members_catalog::InMemoryMembershipCatalog;
use members_core::{
    AccountParts, InMemoryAccountPeople, InMemoryKnownProjects, InMemoryTombstones, Member,
    MembersCore, MembersStores, MembershipCatalog, ProjectLink, ProjectMembers, Role,
};
use members_messaging::{
    CatalogueMembersListener, MEMBER_CATALOG, MEMBER_CATALOG_SHAPE, MemberCatalogRebuild,
};
use messaging::{FakePublisher, Listener};
use outbox::InMemoryOutbox;
use rebuilds_support::{
    InMemoryRebuildRuns, RebuildRequestDTO, RebuildRuns, RebuildStores, Run, Standing, StartedBy,
};
use transactions::{InMemoryTransactions, Transactions};

/// The feature with its list of members rebuilt by the chore and the start listener of its copy of the trash,
/// as the feature wires them.
struct Rebuilding {
    members: MembersCore,
    catalog: Arc<InMemoryMembershipCatalog>,
    clock: Arc<dyn Clock>,
    runs: Arc<InMemoryRebuildRuns>,
    chore: Arc<dyn Chore>,
    start: Arc<dyn Listener>,
}

fn rebuilding() -> Rebuilding {
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let transactions: Arc<dyn Transactions> = Arc::new(InMemoryTransactions::new());
    let catalog = Arc::new(InMemoryMembershipCatalog::new());
    let tombstones = InMemoryTombstones::new();
    let members = MembersCore::new(
        MembersStores {
            store: Arc::new(InMemoryEventStore::new()),
            transactions: transactions.clone(),
            catalog: catalog.clone(),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            projects: Arc::new(InMemoryKnownProjects::new(tombstones.clone())),
            tombstones: Arc::new(tombstones),
        },
        Arc::new(AllowingEverything),
        clock.clone(),
    );
    let runs = Arc::new(InMemoryRebuildRuns::new());
    let rebuilt = members_messaging::PROJECT_TRASH.rebuilt_with(
        "members",
        vec![Arc::new(MemberCatalogRebuild::new(members.clone()))],
        RebuildStores {
            runs: runs.clone(),
            transactions,
            outbox: Arc::new(InMemoryOutbox::new(
                Arc::new(FakePublisher::default()),
                clock.clone(),
            )),
            clock: clock.clone(),
        },
    );

    Rebuilding {
        members,
        catalog,
        clock,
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
            MEMBER_CATALOG,
            &[CatalogueMembersListener::NAME],
            "members",
            MEMBER_CATALOG_SHAPE,
        );
        run.start(an_operator(), 0, self.clock.now());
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

    async fn role_of(&self, project: &str, account: &str) -> Option<Role> {
        self.catalog
            .role_of(None, &ProjectLink::from(project), &AccountId::from(account))
            .await
            .expect("asking should succeed")
    }
}

#[tokio::test]
async fn a_rebuild_lists_the_members_of_every_project_and_forgets_what_has_no_stream() {
    // given: a project's members founded, whose list was never written
    let rebuilding = rebuilding();
    rebuilding
        .members
        .found(None, "project_loom", "account_ada")
        .await
        .expect("founding should succeed");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    rebuilding
        .catalog
        .forget_member_list(&mut transaction, &ProjectLink::from("project_loom"))
        .await
        .expect("forgetting should succeed");
    // and: members listed for a project never founded
    rebuilding
        .catalog
        .remember(
            &mut transaction,
            &ProjectMembers {
                project: ProjectLink::from("project_stray"),
                version: Version::of(1),
                members: vec![Member {
                    account: AccountId::from("account_grace"),
                    role: Role::Owner,
                }],
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the list of members to be rebuilt
    rebuilding.rebuild_started().await;

    // when: the chore comes round
    rebuilding.chore.carry_out().await.expect("a round");

    // then: the founder of the project founded is listed as its owner
    assert_eq!(
        rebuilding.role_of("project_loom", "account_ada").await,
        Some(Role::Owner)
    );
    // and: nobody is listed for the project never founded
    assert_eq!(
        rebuilding.role_of("project_stray", "account_grace").await,
        None
    );
    // and: the rebuild is up to date
    let run = rebuilding
        .runs
        .run_of(MEMBER_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}

#[tokio::test]
async fn a_rebuild_of_the_list_of_members_asked_for_starts_through_the_one_start_listener() {
    // given: the list of members rebuilt beside the copy of the trash
    let rebuilding = rebuilding();

    // when: an operator asks for the list of members to be rebuilt
    rebuilding
        .start
        .handle(
            &RebuildRequestDTO {
                list: MEMBER_CATALOG.to_owned(),
                by: an_operator(),
                requested_at: rebuilding.clock.now(),
            }
            .message(),
        )
        .await
        .expect("the request is taken");

    // then: the rebuild of the list of members runs, started by the operator
    let run = rebuilding
        .runs
        .run_of(MEMBER_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::Running);
    assert_eq!(run.rebuild.started_by, an_operator());
}
