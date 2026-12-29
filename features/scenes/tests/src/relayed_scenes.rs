use std::sync::Arc;
use std::time::Duration;

use authorizing::AllowingEverything;
use belongings::InMemoryBelongings;
use clock::FixedClock;
use eventsourcing::Agent;
use messaging::{Broadcasting, InProcessBroadcasting};
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{FRAGMENT, Remembered, SceneStores, ScenesCore};
use scenes_store::InMemorySceneStore;
use scenes_sync::{LiveScenes, Message, Overheard, Presence};
use tokio::sync::broadcast::Receiver;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::InMemoryTrash;
use yrs::{Doc, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim};

const A_PROJECT: &str = "project_1";
const A_WRITER: usize = 1;

fn a_scenes_core() -> ScenesCore {
    let tombstones = InMemoryTombstones::new();

    ScenesCore::new(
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
            access: crate::kept::heard_of_nobody(),
        },
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_000))),
    )
}

async fn two_instances(core: &ScenesCore) -> (LiveScenes, LiveScenes) {
    let broadcasting: Arc<dyn Broadcasting> = Arc::new(InProcessBroadcasting::new());
    let first = LiveScenes::relaying_over(core.clone(), broadcasting.clone())
        .await
        .expect("the first instance should hear");
    let second = LiveScenes::relaying_over(core.clone(), broadcasting)
        .await
        .expect("the second instance should hear");

    (first, second)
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

fn writes(present: &Presence, saying: &str) {
    let reaction = present
        .receive(Message::JustHappened(a_paragraph(saying)))
        .expect("the edit should apply");
    present.broadcast(Overheard {
        from: A_WRITER,
        frame: reaction
            .to_others
            .expect("an edit is passed on to the others")
            .encode(),
    });
}

async fn next_heard(traffic: &mut Receiver<Overheard>) -> Message {
    let overheard = tokio::time::timeout(Duration::from_secs(1), traffic.recv())
        .await
        .expect("something should be heard in time")
        .expect("the scene should still be heard");

    Message::decode(&overheard.frame).expect("what is heard should be a frame")
}

async fn until_it_reads(present: &Presence, text: &str) {
    tokio::time::timeout(Duration::from_secs(1), async {
        while present.text() != text {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the scene should read {text:?}, not {:?}", present.text()));
}

#[tokio::test]
async fn an_edit_on_one_instance_reaches_the_writers_on_the_other() {
    // given: a scene live on two instances
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let on_first = first.join(scene.id()).await.expect("should join the first");
    let on_second = second
        .join(scene.id())
        .await
        .expect("should join the second");
    let mut heard_on_second = on_second.listen();

    // when: a writer on the first instance writes
    writes(&on_first, "Ada wrote this.");

    // then: the writers on the second instance are passed the edit
    assert!(
        matches!(
            next_heard(&mut heard_on_second).await,
            Message::JustHappened(_)
        ),
        "an edit relayed from another instance reaches the peers here as an edit"
    );
    // and: the scene there holds it
    assert_eq!(on_second.text(), "Ada wrote this.");
}

#[tokio::test]
async fn a_scene_opened_later_is_given_what_the_others_hold_but_have_not_stored() {
    // given: a scene live on one instance, with an edit not stored yet
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let on_first = first.join(scene.id()).await.expect("should join the first");
    writes(&on_first, "Not stored yet.");

    // when: the scene is opened on the second instance
    let on_second = second
        .join(scene.id())
        .await
        .expect("should join the second");

    // then: it is given the edit the first instance holds
    until_it_reads(&on_second, "Not stored yet.").await;
}

#[tokio::test]
async fn awareness_on_one_instance_reaches_the_writers_on_the_other() {
    // given: a scene live on two instances
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let on_first = first.join(scene.id()).await.expect("should join the first");
    let on_second = second
        .join(scene.id())
        .await
        .expect("should join the second");
    let mut heard_on_second = on_second.listen();

    // when: a writer on the first instance says where it is
    on_first.broadcast(Overheard {
        from: A_WRITER,
        frame: Message::Awareness(vec![1, 2, 3]).encode(),
    });

    // then: the writers on the second instance hear it as it was said
    assert_eq!(
        next_heard(&mut heard_on_second).await,
        Message::Awareness(vec![1, 2, 3])
    );
}

#[tokio::test]
async fn an_instance_lets_by_what_it_relayed_itself() {
    // given: a scene live on two instances, with a peer listening on the first
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let on_first = first.join(scene.id()).await.expect("should join the first");
    let on_second = second
        .join(scene.id())
        .await
        .expect("should join the second");
    let mut heard_on_first = on_first.listen();

    // when: a writer on the first instance writes
    writes(&on_first, "Said once.");
    until_it_reads(&on_second, "Said once.").await;

    // then: the first instance's peers hear it once, from the writer
    assert!(matches!(
        next_heard(&mut heard_on_first).await,
        Message::JustHappened(_)
    ));
    let again = tokio::time::timeout(Duration::from_millis(100), heard_on_first.recv()).await;
    assert!(
        again.is_err(),
        "what an instance relayed comes back to it, but is let by"
    );
}

#[tokio::test]
async fn an_edit_relayed_for_a_scene_not_live_here_leaves_it_closed() {
    // given: a scene live on the first instance alone
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let on_first = first.join(scene.id()).await.expect("should join the first");

    // when: a writer there writes
    writes(&on_first, "Only here.");
    tokio::time::sleep(Duration::from_millis(50)).await;

    // then: the second instance does not open the scene for it
    assert!(
        !second.is_live(scene.id()),
        "a scene opens where someone joins it, not where its edits are relayed"
    );
}

#[tokio::test]
async fn a_scene_opened_beside_one_holding_nothing_more_is_passed_nothing() {
    // given: a scene live on one instance, holding only what is stored
    let core = a_scenes_core();
    let (first, second) = two_instances(&core).await;
    let scene = core
        .create(A_PROJECT, &Agent::Local)
        .await
        .expect("should create");
    let _on_first = first.join(scene.id()).await.expect("should join the first");

    // when: the scene is opened on the second instance
    let on_second = second
        .join(scene.id())
        .await
        .expect("should join the second");
    let mut heard_on_second = on_second.listen();

    // then: its peers are passed no empty edit
    let heard = tokio::time::timeout(Duration::from_millis(100), heard_on_second.recv()).await;
    assert!(
        heard.is_err(),
        "an instance that holds nothing more than the asker relays no answer"
    );
}
