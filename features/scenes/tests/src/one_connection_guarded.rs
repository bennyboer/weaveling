use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration as Wait, Instant};

use access::Role;
use async_trait::async_trait;
use authorizing::Authorizer;
use axum::Extension;
use axum_test::{TestServer, WsMessage};
use belongings::InMemoryBelongings;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent};
use live_contract::{SERVER_CLOSING, SESSION_ENDED};
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{FRAGMENT, Remembered, SceneStores, ScenesCore};
use scenes_store::InMemorySceneStore;
use scenes_sync::awareness::Said;
use scenes_sync::{Connection, Envelope, LARGEST_SENT, LiveScenes, Message};
use socket_ends::{Ending, SessionEnd};
use time::OffsetDateTime;
use tokio::sync::Notify;
use tokio::sync::mpsc::{self, UnboundedReceiver};

use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::InMemoryTrash;
use yrs::{Doc, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim};

use crate::kept::Kept;

const PROJECT: &str = "project_1";

fn account(name: &str) -> Agent {
    Agent::Account(AccountId::from(name))
}

struct Guarded {
    kept: Kept,
    service: ScenesCore,
    live: LiveScenes,
    scene: String,
}

async fn a_guarded_scene() -> Guarded {
    let kept = Kept::default();
    let tombstones = InMemoryTombstones::new();
    let service = ScenesCore::new(
        SceneStores {
            store: Arc::new(InMemorySceneStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemorySceneCatalog::new(tombstones.clone())),
            tombstones: Arc::new(tombstones.clone()),
            tasks: Arc::new(InMemoryQuotationRestylingTasks::new()),
            trash: Arc::new(InMemoryTrash::new()),
        },
        Remembered {
            belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
            projects: Arc::new(projects_support::InMemoryKnownProjects::new(
                tombstones.clone(),
            )),
            access: kept.access.clone(),
        },
        kept.authorizer(),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
    );
    kept.give(&service, PROJECT, "account_ada", Some(Role::Owner))
        .await;
    kept.give(&service, PROJECT, "account_bo", Some(Role::Reader))
        .await;
    let scene = service
        .create(PROJECT, &account("account_ada"))
        .await
        .expect("the owner may create a scene")
        .id()
        .to_string();

    Guarded {
        kept,
        live: LiveScenes::new(service.clone()),
        service,
        scene,
    }
}

impl Guarded {
    async fn made(&self, name: &str, role: Role) {
        self.kept
            .give(&self.service, PROJECT, name, Some(role))
            .await;
    }

    async fn removed(&self, name: &str) {
        self.kept.give(&self.service, PROJECT, name, None).await;
    }

    async fn joined_as(&self, name: &str) -> (Connection, UnboundedReceiver<Vec<u8>>) {
        let (to_client, heard) = mpsc::unbounded_channel();
        let mut connection = Connection::new(self.live.clone(), account(name), to_client);
        connection
            .hear(&Envelope::Join(self.scene.clone()).encode())
            .await;

        (connection, heard)
    }

    async fn text(&self) -> String {
        self.service
            .open(&self.scene)
            .await
            .expect("should reopen")
            .text()
    }
}

async fn send(connection: &mut Connection, scene: &str, message: Message) {
    connection
        .hear(
            &Envelope::Carry {
                scene: scene.to_owned(),
                frame: message.encode(),
            }
            .encode(),
        )
        .await;
}

fn a_paragraph(saying: &str) -> Vec<u8> {
    let doc = Doc::new();
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    {
        let mut txn = doc.transact_mut();
        let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
        paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
    }

    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

/// An awareness update telling the state of one client of the editor.
fn telling(client: u64, clock: u64, state: &str) -> Message {
    Message::Awareness(scenes_sync::awareness::encode(&[Said {
        client,
        clock,
        state: state.to_owned(),
    }]))
}

/// The state an editor tells for the given account.
fn as_account(name: &str) -> String {
    format!(r#"{{"account":"{name}"}}"#)
}

async fn everything(heard: &mut UnboundedReceiver<Vec<u8>>) -> Vec<Message> {
    let mut all = Vec::new();
    while let Some(bytes) = tokio::time::timeout(Wait::from_millis(200), heard.recv())
        .await
        .ok()
        .flatten()
    {
        match Envelope::decode(&bytes).expect("the server sends whole envelopes") {
            Envelope::Carry { frame, .. } => {
                all.push(Message::decode(&frame).expect("a carried frame is a sync message"));
            }
            other => panic!("expected a carried frame, got {other:?}"),
        }
    }

    all
}

async fn joined_on_the_socket_as(guarded: &Guarded, name: &str) -> Envelope {
    let server = TestServer::builder()
        .http_transport()
        .build(scenes_sync::router(guarded.live.clone()).served_as(account(name)));
    let mut socket = server
        .get_websocket("/scenes/sync")
        .await
        .into_websocket()
        .await;
    socket
        .send_message(WsMessage::Binary(
            Envelope::Join(guarded.scene.clone()).encode().into(),
        ))
        .await;
    let bytes = tokio::time::timeout(Wait::from_secs(1), socket.receive_bytes())
        .await
        .expect("an answer while it is fresh");

    Envelope::decode(&bytes).expect("a whole envelope")
}

#[tokio::test]
async fn the_socket_asks_for_whoever_opened_it() {
    // given: a scene in a project with members
    let guarded = a_guarded_scene().await;

    // then: a non-member joining on the socket is refused
    assert_eq!(
        joined_on_the_socket_as(&guarded, "account_grace").await,
        Envelope::Refused(guarded.scene.clone())
    );
    // and: the owner joining on the socket is greeted
    assert!(matches!(
        joined_on_the_socket_as(&guarded, "account_ada").await,
        Envelope::Carry { .. }
    ));
}

#[tokio::test]
async fn whoever_may_not_read_the_project_is_refused_the_scene_by_name() {
    // given: a scene in a project with members
    let guarded = a_guarded_scene().await;

    // when: a non-member joins it
    let (_, mut heard_by_grace) = guarded.joined_as("account_grace").await;

    // then: the scene is refused by name
    let bytes = heard_by_grace.recv().await.expect("an answer");
    assert_eq!(
        Envelope::decode(&bytes).expect("a whole envelope"),
        Envelope::Refused(guarded.scene.clone()),
        "grace is told no more than of a scene that is not there"
    );
}

#[tokio::test]
async fn when_who_may_join_cannot_be_asked_the_scene_is_refused() {
    // given: a scene in a project with members
    let guarded = a_guarded_scene().await;
    // and: who may join cannot be asked
    guarded.kept.who.down.store(true, Ordering::Release);

    // when: the owner joins it
    let (_, mut heard_by_ada) = guarded.joined_as("account_ada").await;

    // then: the scene is refused
    let bytes = heard_by_ada.recv().await.expect("an answer");
    assert_eq!(
        Envelope::decode(&bytes).expect("a whole envelope"),
        Envelope::Refused(guarded.scene.clone())
    );
}

#[tokio::test]
async fn a_reader_joins_asks_what_is_there_and_hears_the_edits_of_an_author() {
    // given: a scene in a project with members
    let guarded = a_guarded_scene().await;

    // when: an author and a reader join it
    let (mut ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_ada).await;
    // then: the reader is greeted
    assert!(
        matches!(
            everything(&mut heard_by_bo).await.as_slice(),
            [Message::WhatDoYouHave(_)]
        ),
        "the reader is greeted as an author is"
    );

    // when: the author edits
    send(
        &mut ada,
        &guarded.scene,
        Message::JustHappened(a_paragraph("The loom stood silent.")),
    )
    .await;
    // and: the reader asks what is there
    send(&mut bo, &guarded.scene, Message::WhatDoYouHave(vec![0])).await;

    // then: the reader hears the edit and what it missed
    let to_bo = everything(&mut heard_by_bo).await;
    assert!(
        to_bo
            .iter()
            .any(|message| matches!(message, Message::JustHappened(_)))
            && to_bo
                .iter()
                .any(|message| matches!(message, Message::HereIsWhatYouMissed(_))),
        "bo hears the edit and is told what was missed, got {to_bo:?}"
    );
    // and: the edit is stored
    assert_eq!(guarded.text().await, "The loom stood silent.");
}

#[tokio::test]
async fn what_a_reader_sends_to_change_the_text_goes_nowhere() {
    // given: an author and a reader in a scene
    let guarded = a_guarded_scene().await;
    let (_ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: the reader sends changes to the text
    send(
        &mut bo,
        &guarded.scene,
        Message::JustHappened(a_paragraph("Typed by a reader.")),
    )
    .await;
    send(
        &mut bo,
        &guarded.scene,
        Message::HereIsWhatYouMissed(a_paragraph("Synced by a reader.")),
    )
    .await;

    // then: nobody hears anything
    assert!(everything(&mut heard_by_ada).await.is_empty());
    assert!(everything(&mut heard_by_bo).await.is_empty());
    // and: the text is unchanged
    assert_eq!(guarded.text().await, "");
}

#[tokio::test]
async fn a_reader_is_seen_by_the_others_and_asks_who_is_there() {
    // given: an author and a reader in a scene
    let guarded = a_guarded_scene().await;
    let (_ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: the reader tells where it is and asks who is there
    send(
        &mut bo,
        &guarded.scene,
        telling(7, 1, &as_account("account_bo")),
    )
    .await;
    send(&mut bo, &guarded.scene, Message::WhoIsHere).await;

    // then: the author hears both
    assert_eq!(
        everything(&mut heard_by_ada).await,
        vec![telling(7, 1, &as_account("account_bo")), Message::WhoIsHere],
        "where a reader's cursor is shows for everyone in the scene"
    );
}

#[tokio::test]
async fn what_an_editor_tells_in_the_name_of_another_account_reaches_nobody() {
    // given: two authors' editors in a scene
    let guarded = a_guarded_scene().await;
    let (_ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: bo's editor tells a state in ada's name, and one in no name
    send(
        &mut bo,
        &guarded.scene,
        telling(7, 1, &as_account("account_ada")),
    )
    .await;
    send(
        &mut bo,
        &guarded.scene,
        telling(8, 1, r#"{"user":{"name":"Ada"}}"#),
    )
    .await;

    // then: ada hears neither
    assert!(
        everything(&mut heard_by_ada).await.is_empty(),
        "nobody may show up in a scene as somebody else"
    );
}

#[tokio::test]
async fn whoever_leaves_a_scene_is_gone_for_the_others_at_once() {
    // given: two editors in a scene, bo's having told its state
    let guarded = a_guarded_scene().await;
    let (_ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    send(
        &mut bo,
        &guarded.scene,
        telling(7, 3, &as_account("account_bo")),
    )
    .await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: bo's editor leaves the scene
    bo.hear(&Envelope::Leave(guarded.scene.clone()).encode())
        .await;

    // then: ada hears at once that its client is gone, at the clock it last told
    assert_eq!(
        everything(&mut heard_by_ada).await,
        vec![telling(7, 3, "null")],
        "a departed editor must not linger until the others stop waiting for it"
    );
}

#[tokio::test]
async fn whoever_drops_their_connection_is_gone_for_the_others_at_once() {
    // given: two editors in a scene, bo's having told its state
    let guarded = a_guarded_scene().await;
    let (_ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    send(
        &mut bo,
        &guarded.scene,
        telling(7, 2, &as_account("account_bo")),
    )
    .await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: bo's connection drops
    drop(bo);

    // then: ada hears at once that its client is gone
    assert_eq!(
        everything(&mut heard_by_ada).await,
        vec![telling(7, 2, "null")]
    );
}

async fn asking_again(connection: &mut Connection) {
    let scene = tokio::time::timeout(Wait::from_secs(1), connection.access_changed())
        .await
        .expect("a change to the members is heard");
    connection.ask_again(scene).await;
}

#[tokio::test]
async fn a_member_removed_is_refused_the_scene_they_had_joined_and_heard_no_more() {
    // given: an owner and a member in a scene
    let guarded = a_guarded_scene().await;
    let (mut ada, mut heard_by_ada) = guarded.joined_as("account_ada").await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_ada).await;
    everything(&mut heard_by_bo).await;

    // when: the member is removed and both connections ask again
    guarded.removed("account_bo").await;
    asking_again(&mut bo).await;
    asking_again(&mut ada).await;

    // then: the removed member is refused the scene
    let bytes = tokio::time::timeout(Wait::from_secs(1), heard_by_bo.recv())
        .await
        .expect("told while it is fresh")
        .expect("an answer");
    assert_eq!(
        Envelope::decode(&bytes).expect("a whole envelope"),
        Envelope::Refused(guarded.scene.clone())
    );
    // when: each sends to the scene
    send(
        &mut bo,
        &guarded.scene,
        telling(7, 1, &as_account("account_bo")),
    )
    .await;
    send(
        &mut ada,
        &guarded.scene,
        Message::JustHappened(a_paragraph("Not for Bo.")),
    )
    .await;
    // then: neither hears the other
    assert!(everything(&mut heard_by_ada).await.is_empty());
    assert!(
        everything(&mut heard_by_bo).await.is_empty(),
        "nothing more of the scene reaches whoever left it"
    );
    // and: the owner's edit is stored
    assert_eq!(guarded.text().await, "Not for Bo.", "the owner writes on");
}

#[tokio::test]
async fn a_reader_made_an_author_writes_and_an_author_made_a_reader_no_longer_does() {
    // given: a reader in a scene
    let guarded = a_guarded_scene().await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_bo).await;

    // when: the reader is made an author
    guarded.made("account_bo", Role::Author).await;
    asking_again(&mut bo).await;
    // and: edits the scene
    send(
        &mut bo,
        &guarded.scene,
        Message::JustHappened(a_paragraph("Bo writes now.")),
    )
    .await;
    // then: the edit is stored
    assert_eq!(guarded.text().await, "Bo writes now.");

    // when: the author is made a reader again
    guarded.made("account_bo", Role::Reader).await;
    asking_again(&mut bo).await;
    // and: edits the scene
    send(
        &mut bo,
        &guarded.scene,
        Message::JustHappened(a_paragraph("And no more.")),
    )
    .await;
    // then: the edit is not stored
    assert_eq!(guarded.text().await, "Bo writes now.");
}

#[tokio::test]
async fn when_who_may_stay_cannot_be_asked_the_scene_is_refused() {
    // given: a member in a scene
    let guarded = a_guarded_scene().await;
    let (mut bo, mut heard_by_bo) = guarded.joined_as("account_bo").await;
    everything(&mut heard_by_bo).await;

    // when: the members change while who may stay cannot be asked
    guarded.kept.who.down.store(true, Ordering::Release);
    guarded.kept.access.access_changed(PROJECT);
    asking_again(&mut bo).await;

    // then: the scene is refused
    let bytes = tokio::time::timeout(Wait::from_secs(1), heard_by_bo.recv())
        .await
        .expect("told while it is fresh")
        .expect("an answer");
    assert_eq!(
        Envelope::decode(&bytes).expect("a whole envelope"),
        Envelope::Refused(guarded.scene.clone())
    );
}

#[tokio::test]
async fn the_socket_asks_again_when_the_members_change() {
    // given: a member joined on the socket
    let guarded = a_guarded_scene().await;
    let server = TestServer::builder()
        .http_transport()
        .build(scenes_sync::router(guarded.live.clone()).served_as(account("account_bo")));
    let mut socket = server
        .get_websocket("/scenes/sync")
        .await
        .into_websocket()
        .await;
    socket
        .send_message(WsMessage::Binary(
            Envelope::Join(guarded.scene.clone()).encode().into(),
        ))
        .await;
    _ = tokio::time::timeout(Wait::from_secs(1), socket.receive_bytes())
        .await
        .expect("greeted while it is fresh");

    // when: the member is removed
    guarded.removed("account_bo").await;

    // then: the socket refuses the scene
    let bytes = tokio::time::timeout(Wait::from_secs(1), socket.receive_bytes())
        .await
        .expect("told while it is fresh");
    assert_eq!(
        Envelope::decode(&bytes).expect("a whole envelope"),
        Envelope::Refused(guarded.scene.clone())
    );
}

struct Signing(Notify);

#[async_trait]
impl Ending for Signing {
    async fn reached(&self) {
        self.0.notified().await;
    }
}

#[tokio::test]
async fn the_socket_is_closed_as_such_when_its_session_ends() {
    // given: a socket opened in a session
    let guarded = a_guarded_scene().await;
    let signing = Arc::new(Signing(Notify::new()));
    let server = TestServer::builder().http_transport().build(
        scenes_sync::router(guarded.live.clone())
            .served_as(account("account_bo"))
            .layer(Extension(SessionEnd::of(signing.clone()))),
    );
    let mut socket = server
        .get_websocket("/scenes/sync")
        .await
        .into_websocket()
        .await;

    // when: the session ends
    signing.0.notify_one();

    // then: the socket is closed as ended by its session
    assert!(matches!(
        tokio::time::timeout(Wait::from_secs(1), socket.receive_message()).await,
        Ok(WsMessage::Close(Some(frame))) if u16::from(frame.code) == SESSION_ENDED
    ));
}

#[tokio::test]
async fn the_socket_stops_taking_edits_when_the_server_closes_and_is_waited_for_until_it_has() {
    // given: an open socket
    let guarded = a_guarded_scene().await;
    let shutdown = socket_ends::Shutdown::new();
    let server = TestServer::builder().http_transport().build(
        scenes_sync::router(guarded.live.clone())
            .served_as(account("account_bo"))
            .layer(Extension(shutdown.clone())),
    );
    let mut socket = server
        .get_websocket("/scenes/sync")
        .await
        .into_websocket()
        .await;
    // and: the server not drained while it is open
    let open = tokio::time::timeout(Wait::from_millis(50), shutdown.drained()).await;

    // when: the server closes
    shutdown.close();

    // then: the open socket was waited for
    assert!(open.is_err(), "an open socket is waited for");
    // and: the socket is closed as the server closing
    assert!(matches!(
        tokio::time::timeout(Wait::from_secs(1), socket.receive_message()).await,
        Ok(WsMessage::Close(Some(frame))) if u16::from(frame.code) == SERVER_CLOSING
    ));
    // and: the server is drained
    assert!(
        tokio::time::timeout(Wait::from_secs(1), shutdown.drained())
            .await
            .is_ok(),
        "told the server is closing, it takes no more edits and lets the scenes be settled"
    );
}

#[tokio::test]
async fn a_message_larger_than_any_scene_sent_ends_the_socket() {
    // given: the owner joined to a scene on the socket
    let guarded = a_guarded_scene().await;
    let server = TestServer::builder()
        .http_transport()
        .build(scenes_sync::router(guarded.live.clone()).served_as(account("account_ada")));
    let mut socket = server
        .get_websocket("/scenes/sync")
        .await
        .into_websocket()
        .await;
    socket
        .send_message(WsMessage::Binary(
            Envelope::Join(guarded.scene.clone()).encode().into(),
        ))
        .await;
    tokio::time::timeout(Wait::from_secs(1), socket.receive_bytes())
        .await
        .expect("greeted while it is fresh");

    // when: a message larger than any scene is sent
    let sending = tokio::spawn(async move {
        socket
            .send_message(WsMessage::Binary(vec![0; LARGEST_SENT + 1].into()))
            .await;
    });
    let _ended_while_sending = tokio::time::timeout(Wait::from_secs(1), sending).await;
    tokio::time::sleep(Wait::from_millis(100)).await;

    // then: the socket is ended rather than the message kept, so the scene it had joined is left and let go
    guarded.live.sweep(Instant::now()).await;
    assert!(
        !guarded
            .live
            .is_live(guarded.scene.parse().expect("a scene id")),
        "nobody is left in the scene"
    );
}
