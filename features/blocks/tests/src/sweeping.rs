use accounts_contract::SIGNED_UP;
use blocks_core::{BlockedFrom, BlockedSubject, ProjectLink};
use blocks_messaging::{
    ForgetBlocksOfTheGoneListener, ForgetDeletedAccountsListener, RememberProjectsListener,
    SWEEP_ACCOUNT, SWEEP_PROJECT, SweepAccountDTO, SweepProjectDTO,
};
use eventsourcing::{AccountId, Agent};
use inbox::Inboxed;
use messaging::{Listener, Message, RoutingKey};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::wiring;
use crate::wiring::{THE_LOOM, THE_SHED, Wired, ada, grace};

struct Listening {
    wired: Wired,
    projects: Inboxed<RememberProjectsListener>,
    accounts: Inboxed<ForgetDeletedAccountsListener>,
    sweeping: ForgetBlocksOfTheGoneListener,
}

async fn listening() -> Listening {
    let wired = wiring::a_workbench().await;

    Listening {
        projects: wiring::inboxed(RememberProjectsListener::new(
            wired.blocks.clone(),
            wired.outbox.clone(),
            wired.clock.clone(),
        )),
        accounts: wiring::inboxed(ForgetDeletedAccountsListener::new(
            wired.blocks.clone(),
            wired.outbox.clone(),
            wired.clock.clone(),
        )),
        sweeping: ForgetBlocksOfTheGoneListener::new(wired.blocks.clone()),
        wired,
    }
}

fn a_deletion_of_the_loom() -> Message {
    eventpublishing::published(
        projects_contract::DELETED,
        "project",
        THE_LOOM,
        4,
        json!({ "version": 0, "name": "DELETED" }),
        &Agent::System,
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn an_account_message(routing: &str, event: Value) -> Message {
    eventpublishing::published(
        routing,
        "account",
        "account_ada",
        9,
        event,
        &Agent::Account(AccountId::from("account_ada")),
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn a_deletion_of_ada() -> Message {
    crate::sweeping::an_account_message(
        accounts_contract::DELETED,
        json!({ "version": 9, "name": "DELETED" }),
    )
}

impl Listening {
    async fn keeping_out(&self, project: &str, agent: &Agent) {
        self.wired
            .blocks
            .block(
                BlockedSubject::Project(ProjectLink::from(project)),
                BlockedFrom::Inviting,
                agent,
            )
            .await
            .expect("a known project is blocked");
    }

    async fn kept_out_by(&self, agent: &Agent) -> Vec<String> {
        self.wired
            .blocks
            .blocks_of(agent)
            .await
            .expect("listed")
            .into_iter()
            .filter_map(|block| match block.subject {
                blocks_core::ListedSubject::Project { id, .. } => Some(id.to_string()),
                blocks_core::ListedSubject::Instance => None,
            })
            .collect()
    }

    async fn hears(&self, listener: &dyn Listener, message: &Message) {
        listener
            .handle(message)
            .await
            .expect("the listener takes it in");
    }

    async fn swept(&self) {
        self.wired.followed_up_by(&[&self.sweeping]).await;
    }
}

#[tokio::test]
async fn a_project_heard_deleted_asks_for_its_blocks_to_be_swept_and_they_go() {
    // given: ada and grace keeping the loom out, and ada the shed
    let listening = crate::sweeping::listening().await;
    listening.keeping_out(THE_LOOM, &ada()).await;
    listening.keeping_out(THE_LOOM, &grace()).await;
    listening.keeping_out(THE_SHED, &ada()).await;

    // when: the loom is heard deleted
    listening
        .hears(&listening.projects, &a_deletion_of_the_loom())
        .await;

    // then: it asks for the loom's blocks to be swept
    let follow_ups = listening.wired.follow_ups().await;
    assert_eq!(follow_ups.len(), 1);
    assert_eq!(follow_ups[0].routing.to_string(), SWEEP_PROJECT);
    assert_eq!(
        follow_ups[0]
            .payload_as::<SweepProjectDTO>()
            .expect("a follow-up is shaped as declared"),
        SweepProjectDTO {
            project: THE_LOOM.to_owned(),
        }
    );
    // when: the sweep is followed up
    listening.swept().await;

    // then: the loom is kept out by nobody, and the shed still by ada
    assert_eq!(listening.kept_out_by(&ada()).await, vec![THE_SHED]);
    assert!(listening.kept_out_by(&grace()).await.is_empty());
}

#[tokio::test]
async fn an_account_heard_deleted_asks_for_its_blocks_to_be_swept_and_they_go() {
    // given: ada keeping the loom and the shed out, and grace the loom
    let listening = crate::sweeping::listening().await;
    listening.keeping_out(THE_LOOM, &ada()).await;
    listening.keeping_out(THE_SHED, &ada()).await;
    listening.keeping_out(THE_LOOM, &grace()).await;
    // and: the listener hears an account deleted
    assert!(
        listening
            .accounts
            .hears(&RoutingKey::parse(accounts_contract::DELETED).expect("a declared key"))
    );

    // when: ada's account is heard deleted
    listening
        .hears(&listening.accounts, &a_deletion_of_ada())
        .await;

    // then: it asks for her blocks to be swept
    let follow_ups = listening.wired.follow_ups().await;
    assert_eq!(follow_ups.len(), 1);
    assert_eq!(follow_ups[0].routing.to_string(), SWEEP_ACCOUNT);
    assert_eq!(
        follow_ups[0]
            .payload_as::<SweepAccountDTO>()
            .expect("a follow-up is shaped as declared"),
        SweepAccountDTO {
            account: "account_ada".to_owned(),
        }
    );
    // when: the sweep is followed up
    listening.swept().await;

    // then: ada keeps nothing out, and grace still the loom
    assert!(listening.kept_out_by(&ada()).await.is_empty());
    assert_eq!(listening.kept_out_by(&grace()).await, vec![THE_LOOM]);
}

#[tokio::test]
async fn sweeping_again_is_harmless() {
    // given: ada keeping the loom out, and the loom heard deleted and swept
    let listening = crate::sweeping::listening().await;
    listening.keeping_out(THE_LOOM, &ada()).await;
    listening
        .hears(&listening.projects, &a_deletion_of_the_loom())
        .await;
    listening.swept().await;

    // when: the same sweep comes again
    let follow_ups = listening.wired.follow_ups().await;
    listening.hears(&listening.sweeping, &follow_ups[0]).await;

    // then: nothing is kept out, and nothing failed
    assert!(listening.kept_out_by(&ada()).await.is_empty());
}

#[tokio::test]
async fn more_blocks_than_a_page_are_swept_page_after_page() {
    // given: ada keeping out more projects than a sweep reads at a time
    let listening = crate::sweeping::listening().await;
    let projects: Vec<String> = (0..120).map(|each| format!("project_{each:03}")).collect();
    for project in &projects {
        wiring::known(&listening.wired, project, project).await;
        listening.keeping_out(project, &ada()).await;
    }

    // when: her account is heard deleted, and the sweep followed up
    listening
        .hears(&listening.accounts, &a_deletion_of_ada())
        .await;
    listening.swept().await;

    // then: she keeps nothing out
    assert!(listening.kept_out_by(&ada()).await.is_empty());
}

#[tokio::test]
async fn what_tells_no_account_deleted_is_refused() {
    // given: the listener asking for a deleted account's blocks to be swept
    let listening = crate::sweeping::listening().await;

    // when: an account's sign-up is heard
    let heard = listening
        .accounts
        .handle(&crate::sweeping::an_account_message(
            SIGNED_UP,
            json!({ "version": 1, "name": "SIGNED_UP", "personal": { "name": "Ada", "email": "ada@example.com" } }),
        ))
        .await;

    // then: it is refused, and nothing is asked for
    assert!(heard.is_err());
    assert!(listening.wired.follow_ups().await.is_empty());
}
