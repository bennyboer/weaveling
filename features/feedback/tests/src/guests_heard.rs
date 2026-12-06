use std::sync::Arc;

use access::{InMemoryAccess, KeptAccess};
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, GuestId, InMemoryEventStore};
use feedback_catalog::{
    InMemoryAccountNameCatalog, InMemoryFeedbackCatalog, InMemoryGuestNameCatalog,
    InMemoryReadingCopyCatalog,
};
use feedback_core::{FeedbackCore, GuestNameCatalog, NobodyFollows, ReadingCopyLink};
use feedback_messaging::{LetGuestsGiveFeedbackListener, RememberGuestNamesListener};
use guest_access::{GuestAccessCatalog, InMemoryGuestAccess, Subject};
use guests_contract::{JOINED, LET_BACK_IN, RENAMED, SHUT_OUT};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, Message, RoutingKey};
use serde_json::{Value, json};
use transacting::InMemoryTransactions;

const FOR_LENA: &str = "copy_for_lena";

/// The feedback, what it keeps of guests, and its listeners for them.
struct Hearing {
    feedback: FeedbackCore,
    names: Arc<InMemoryGuestNameCatalog>,
    access: Arc<InMemoryGuestAccess>,
    listeners: Vec<Box<dyn Listener>>,
}

impl Hearing {
    async fn told(&self, message: &Message) {
        for listener in &self.listeners {
            if listener.hears(&message.routing) {
                listener
                    .handle(message)
                    .await
                    .expect("what the guests tell is taken in");
            }
        }
    }

    async fn name_of_priya(&self) -> Option<String> {
        let priya = GuestId::from("guest_priya");

        self.names
            .names_of(std::slice::from_ref(&priya))
            .await
            .expect("asking should succeed")
            .remove(&priya)
    }

    async fn subjects_of(&self, guest: &Agent) -> Vec<Subject> {
        self.access
            .subjects_of(guest)
            .await
            .expect("asking should succeed")
    }
}

fn hearing() -> Hearing {
    let clock = Arc::new(FixedClock::new(clock::at(1_700_000_000)));
    let transactions = Arc::new(InMemoryTransactions::new());
    let access = KeptAccess::new(Arc::new(InMemoryAccess::new()));
    let names = Arc::new(InMemoryGuestNameCatalog::new());
    let guest_access = Arc::new(InMemoryGuestAccess::new());
    let feedback = FeedbackCore::new(
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryFeedbackCatalog::new()),
        Arc::new(InMemoryReadingCopyCatalog::new()),
        Arc::new(InMemoryAccountNameCatalog::new()),
        names.clone(),
        guest_access.clone(),
        Arc::new(NobodyFollows),
        transactions.clone(),
        access.clone(),
        Arc::new(access),
        clock.clone(),
    );
    let inbox = Arc::new(InMemoryInbox::new(clock));
    let listeners: Vec<Box<dyn Listener>> = vec![
        Box::new(Inboxed::new(
            RememberGuestNamesListener::new(feedback.clone()),
            transactions.clone(),
            inbox.clone(),
        )),
        Box::new(Inboxed::new(
            LetGuestsGiveFeedbackListener::new(feedback.clone()),
            transactions,
            inbox,
        )),
    ];

    Hearing {
        feedback,
        names,
        access: guest_access,
        listeners,
    }
}

/// The guests telling of a guest, at a version of them.
fn told_of(guest: &str, routing: &str, version: u64, event: Value) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        json!({
            "event": event,
            "aggregate": { "id": guest, "kind": "guest", "version": version },
            "agent": { "kind": "guest", "id": guest },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": "project_loom" },
        }),
        clock::at(1_700_000_000),
    )
}

fn priya_joined() -> Message {
    told_of(
        "guest_priya",
        JOINED,
        1,
        json!({
            "version": 0,
            "name": "JOINED",
            "invitation": "guest_invitation_1",
            "subject": format!("reading_copy:{FOR_LENA}"),
            "guest_name": "Priya",
        }),
    )
}

fn priya_renamed() -> Message {
    told_of(
        "guest_priya",
        RENAMED,
        2,
        json!({ "version": 1, "name": "RENAMED", "guest_name": "Priya R." }),
    )
}

fn marta_joined() -> Message {
    told_of(
        "guest_of_marta",
        JOINED,
        1,
        json!({
            "version": 0,
            "name": "JOINED",
            "invitation": "guest_invitation_1",
            "subject": format!("reading_copy:{FOR_LENA}"),
            "account": "account_marta",
        }),
    )
}

fn priya() -> Agent {
    Agent::Guest(GuestId::from("guest_priya"))
}

#[tokio::test]
async fn a_guest_who_joined_is_let_in_under_the_name_they_go_by_until_their_copy_is_deleted() {
    // given: the feedback hearing of guests
    let hearing = hearing();

    // when: priya joins the copy for lena, and is renamed
    hearing.told(&priya_joined()).await;
    hearing.told(&priya_renamed()).await;

    // then: she is let in to the copy, and named by the name she goes by
    assert_eq!(
        hearing.subjects_of(&priya()).await,
        vec![Subject::new("reading_copy", FOR_LENA)]
    );
    assert_eq!(hearing.name_of_priya().await.as_deref(), Some("Priya R."));

    // when: the copy is deleted, and her joining is heard once more, late
    hearing
        .feedback
        .reading_copy_deleted(
            None,
            &ReadingCopyLink::from(FOR_LENA),
            clock::at(1_700_000_100),
        )
        .await
        .expect("forgetting the copy should succeed");
    hearing.told(&priya_joined()).await;

    // then: she is let in nowhere
    assert_eq!(hearing.subjects_of(&priya()).await, vec![]);
}

#[tokio::test]
async fn an_account_that_joined_is_let_in_as_itself_and_named_by_no_guest_s_name() {
    // given: the feedback hearing of guests
    let hearing = hearing();

    // when: marta, an account, joins the copy for lena as herself
    hearing.told(&marta_joined()).await;

    // then: she is let in to the copy as her account
    assert_eq!(
        hearing
            .subjects_of(&Agent::Account(AccountId::from("account_marta")))
            .await,
        vec![Subject::new("reading_copy", FOR_LENA)]
    );
    // and: no guest is named for her, as she goes by her account's name
    assert!(
        hearing
            .names
            .names_of(&[GuestId::from("guest_of_marta")])
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

#[tokio::test]
async fn a_guest_let_back_in_stays_in_whatever_order_their_shut_out_and_let_back_in_are_heard() {
    // given: the feedback hearing of guests, and priya, who joined the copy for lena
    let hearing = hearing();
    hearing.told(&priya_joined()).await;
    let on_lena_s = || json!({ "subject": format!("reading_copy:{FOR_LENA}") });
    let shut_out = told_of(
        "guest_priya",
        SHUT_OUT,
        2,
        json!({ "version": 0, "name": "SHUT_OUT", "subject": on_lena_s()["subject"] }),
    );
    let let_back_in = told_of(
        "guest_priya",
        LET_BACK_IN,
        3,
        json!({ "version": 0, "name": "LET_BACK_IN", "subject": on_lena_s()["subject"] }),
    );

    // when: she is let back in, and her being shut out is heard only then, late
    hearing.told(&let_back_in).await;
    hearing.told(&shut_out).await;

    // then: she is let in, as being let back in is the newer word
    assert_eq!(
        hearing.subjects_of(&priya()).await,
        vec![Subject::new("reading_copy", FOR_LENA)]
    );
}

#[tokio::test]
async fn a_guest_shut_out_gives_feedback_on_their_copy_no_more() {
    // given: the feedback hearing of guests, and priya, who joined the copy for lena
    let hearing = hearing();
    hearing.told(&priya_joined()).await;

    // when: she is shut out
    hearing
        .told(&told_of(
            "guest_priya",
            SHUT_OUT,
            2,
            json!({ "version": 0, "name": "SHUT_OUT", "subject": format!("reading_copy:{FOR_LENA}") }),
        ))
        .await;

    // then: she is let in nowhere, while the name she goes by stays, for what she gave
    assert_eq!(hearing.subjects_of(&priya()).await, vec![]);
    assert_eq!(hearing.name_of_priya().await.as_deref(), Some("Priya"));
}
