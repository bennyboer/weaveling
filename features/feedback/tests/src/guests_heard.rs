use std::sync::Arc;

use access::{InMemoryAccess, KeptAccess};
use account_names::InMemoryAccountNames;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, GuestId, InMemoryEventStore};
use feedback_catalog::{
    InMemoryFeedbackCatalog, InMemoryGuestNameCatalog, InMemoryKnownProjectGuestCatalog,
    InMemoryReadingCopyCatalog, InMemoryWatchCatalog,
};
use feedback_core::{
    FeedbackCore, GuestNameCatalog, KnownProjectGuestCatalog, NobodyFollows, ReadingCopyLink,
};
use feedback_messaging::{
    LetGuestsGiveFeedbackListener, RememberGuestNamesListener, RememberKnownProjectGuestsListener,
};
use guest_access::{GuestAccessCatalog, InMemoryGuestAccess, Subject};
use guests_contract::{FORGOTTEN, JOINED, LET_BACK_IN, RENAMED, SHUT_OUT, known_project_guest};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, Message, RoutingKey};
use serde_json::{Value, json};
use transacting::InMemoryTransactions;

const FOR_LENA: &str = "copy_for_lena";

/// The feedback, what it keeps of guests, and its listeners for them.
struct Hearing {
    feedback: FeedbackCore,
    names: Arc<InMemoryGuestNameCatalog>,
    known: Arc<InMemoryKnownProjectGuestCatalog>,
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

    /// Those of priya's guests the feedback would tell of mentions.
    async fn told_of_mentions(&self) -> Vec<GuestId> {
        let mut told: Vec<GuestId> = self
            .known
            .told_of_mentions_among(&[
                GuestId::from("guest_priya"),
                GuestId::from("guest_priya_on_the_weft"),
            ])
            .await
            .expect("asking should succeed")
            .into_iter()
            .collect();
        told.sort_by_key(ToString::to_string);

        told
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
    let known = Arc::new(InMemoryKnownProjectGuestCatalog::new());
    let guest_access = Arc::new(InMemoryGuestAccess::new());
    let feedback = FeedbackCore::new(
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryFeedbackCatalog::new()),
        Arc::new(InMemoryReadingCopyCatalog::new()),
        Arc::new(InMemoryAccountNames::new()),
        names.clone(),
        known.clone(),
        guest_access.clone(),
        Arc::new(NobodyFollows),
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryWatchCatalog::new()),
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
            RememberKnownProjectGuestsListener::new(feedback.clone()),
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
        known,
        access: guest_access,
        listeners,
    }
}

/// The guests telling of a guest, at a version of them, the subject they joined in the context.
fn told_of(guest: &str, routing: &str, version: u64, event: Value) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        json!({
            "event": event,
            "aggregate": { "id": guest, "kind": "guest", "version": version },
            "agent": { "kind": "guest", "id": guest },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": "project_loom", "subject": format!("reading_copy:{FOR_LENA}") },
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

/// The guests telling of whom the loom knows priya as, at a version and a time of hers.
fn told_of_known(routing: &str, version: u64, seconds: i64, event: Value) -> Message {
    let at = clock::at(seconds);

    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        json!({
            "event": event,
            "aggregate": { "id": "known_project_guest_priya", "kind": "known-project-guest", "version": version },
            "agent": { "kind": "system" },
            "occurred_at": clock::text::serialize(at),
            "context": { "project": "project_loom" },
        }),
        at,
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
        .forget_reading_copy(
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
    let shut_out = told_of(
        "guest_priya",
        SHUT_OUT,
        2,
        json!({ "version": 0, "name": "SHUT_OUT" }),
    );
    let let_back_in = told_of(
        "guest_priya",
        LET_BACK_IN,
        3,
        json!({ "version": 0, "name": "LET_BACK_IN" }),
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
            json!({ "version": 0, "name": "SHUT_OUT" }),
        ))
        .await;

    // then: she is let in nowhere, while the name she goes by stays, for what she gave
    assert_eq!(hearing.subjects_of(&priya()).await, vec![]);
    assert_eq!(hearing.name_of_priya().await.as_deref(), Some("Priya"));
}

/// A message as told some seconds after the others.
fn later(message: Message, seconds: i64) -> Message {
    Message {
        occurred_at: clock::at(1_700_000_000 + seconds),
        ..message
    }
}

fn marta() -> Agent {
    Agent::Account(AccountId::from("account_marta"))
}

#[tokio::test]
async fn a_guest_forgotten_gives_feedback_no_more_until_they_join_again_after() {
    // given: the feedback hearing of guests, and priya and marta, who joined the copy for lena
    let hearing = hearing();
    hearing.told(&priya_joined()).await;
    hearing.told(&marta_joined()).await;
    let lena_s = vec![Subject::new("reading_copy", FOR_LENA)];

    // when: priya is forgotten, and only then is her being let back in, told before, heard late
    hearing
        .told(&later(
            told_of(
                "guest_priya",
                FORGOTTEN,
                4,
                json!({ "version": 0, "name": "FORGOTTEN" }),
            ),
            1_000,
        ))
        .await;
    hearing
        .told(&later(
            told_of(
                "guest_priya",
                LET_BACK_IN,
                3,
                json!({ "version": 0, "name": "LET_BACK_IN" }),
            ),
            500,
        ))
        .await;

    // then: she is let in nowhere, and marta is still let in
    assert_eq!(hearing.subjects_of(&priya()).await, vec![]);
    assert_eq!(hearing.subjects_of(&marta()).await, lena_s);

    // when: marta is forgotten too, and joins the copy again after
    let mut forgotten = later(
        told_of(
            "guest_of_marta",
            FORGOTTEN,
            2,
            json!({ "version": 0, "name": "FORGOTTEN" }),
        ),
        1_000,
    );
    forgotten.payload["context"]["account"] = json!("account_marta");
    hearing.told(&forgotten).await;
    assert_eq!(hearing.subjects_of(&marta()).await, vec![]);
    hearing.told(&later(marta_joined(), 2_000)).await;

    // then: she is let in again, as she joined after she was forgotten
    assert_eq!(hearing.subjects_of(&marta()).await, lena_s);
}

#[tokio::test]
async fn a_guest_forgotten_is_named_no_more_however_late_their_renaming_comes() {
    // given: the feedback hearing of guests, and priya, who joined the copy for lena
    let hearing = hearing();
    hearing.told(&priya_joined()).await;

    // when: she is forgotten, and only then is her renaming heard, late
    hearing
        .told(&later(
            told_of(
                "guest_priya",
                FORGOTTEN,
                4,
                json!({ "version": 0, "name": "FORGOTTEN" }),
            ),
            1_000,
        ))
        .await;
    hearing.told(&priya_renamed()).await;

    // then: she is named no more, so what she gave is named by nobody
    assert_eq!(hearing.name_of_priya().await, None);
}

#[tokio::test]
async fn a_guest_is_told_of_mentions_while_whom_their_project_knows_them_as_consents_by_mail() {
    // given: the feedback hearing of guests
    let hearing = hearing();

    // when: priya joins the loom and its weft as whom the loom knows, consenting to mentions by mail on the loom
    for told in [
        told_of_known(
            known_project_guest::JOINED,
            1,
            1_000,
            json!({ "version": 0, "name": "JOINED", "guest": "guest_priya" }),
        ),
        told_of_known(
            known_project_guest::CONSENT_GIVEN,
            2,
            1_000,
            json!({ "version": 0, "name": "CONSENT_GIVEN", "purpose": "mentions-by-mail" }),
        ),
        told_of_known(
            known_project_guest::JOINED,
            3,
            2_000,
            json!({ "version": 0, "name": "JOINED", "guest": "guest_priya_on_the_weft" }),
        ),
        told_of_known(
            known_project_guest::CONSENT_WITHDRAWN,
            4,
            2_500,
            json!({ "version": 0, "name": "CONSENT_WITHDRAWN", "purpose": "telegrams" }),
        ),
    ] {
        hearing.told(&told).await;
    }

    // then: both her guests are told of mentions, a purpose not the feedback's changing nothing
    assert_eq!(
        hearing.told_of_mentions().await,
        [
            GuestId::from("guest_priya"),
            GuestId::from("guest_priya_on_the_weft")
        ]
    );

    // when: her guest on the loom leaves
    hearing
        .told(&told_of_known(
            known_project_guest::LEFT,
            5,
            3_000,
            json!({ "version": 0, "name": "LEFT", "guest": "guest_priya" }),
        ))
        .await;

    // then: only the one on the weft is told of mentions
    assert_eq!(
        hearing.told_of_mentions().await,
        [GuestId::from("guest_priya_on_the_weft")]
    );

    // when: she withdraws her consent
    hearing
        .told(&told_of_known(
            known_project_guest::CONSENT_WITHDRAWN,
            6,
            4_000,
            json!({ "version": 0, "name": "CONSENT_WITHDRAWN", "purpose": "mentions-by-mail" }),
        ))
        .await;

    // then: none is
    assert!(hearing.told_of_mentions().await.is_empty());
}

#[tokio::test]
async fn whom_a_project_forgot_is_told_of_mentions_no_more() {
    // given: priya joined the loom, consenting to mentions by mail
    let hearing = hearing();
    hearing
        .told(&told_of_known(
            known_project_guest::JOINED,
            1,
            1_000,
            json!({ "version": 0, "name": "JOINED", "guest": "guest_priya" }),
        ))
        .await;
    hearing
        .told(&told_of_known(
            known_project_guest::CONSENT_GIVEN,
            2,
            1_000,
            json!({ "version": 0, "name": "CONSENT_GIVEN", "purpose": "mentions-by-mail" }),
        ))
        .await;

    // when: the loom forgets her
    hearing
        .told(&told_of_known(
            known_project_guest::FORGOTTEN,
            3,
            2_000,
            json!({ "version": 0, "name": "FORGOTTEN" }),
        ))
        .await;

    // then: she is told of mentions no more
    assert!(hearing.told_of_mentions().await.is_empty());
}
