use std::sync::Arc;

use authorizing::AllowingEverything;
use belongings::InMemoryBelongings;
use clock::FixedClock;
use eventsourcing::Agent;
use ideas_contract::{CAPTURED, DISCARDED};
use inbox::{InMemoryInbox, Inboxed};
use messaging::{Listener, Message, RoutingKey, Subscription};
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{IdeaLink, Remembered, SceneId, SceneStores, ScenesCore, ScenesError};
use scenes_messaging::{RememberProjectsOfIdeasListener, UnlinkOnDiscardListener};
use scenes_store::InMemorySceneStore;
use serde_json::json;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use trash_keeping::InMemoryTrash;

const A_PROJECT: &str = "project_1";

struct Wired {
    scenes: ScenesCore,
    unlink: Inboxed<UnlinkOnDiscardListener>,
    remember: Inboxed<RememberProjectsOfIdeasListener>,
}

fn a_workbench() -> Wired {
    let transactions = Arc::new(InMemoryTransactions::new());
    let clock = Arc::new(FixedClock::new(clock::at(1_000)));
    let tombstones = InMemoryTombstones::new();
    let scenes = ScenesCore::new(
        SceneStores {
            store: Arc::new(InMemorySceneStore::new()),
            transactions: transactions.clone(),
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
        clock.clone(),
    );

    Wired {
        unlink: Inboxed::new(
            UnlinkOnDiscardListener::new(scenes.clone()),
            transactions.clone(),
            Arc::new(InMemoryInbox::new(clock.clone())),
        ),
        remember: Inboxed::new(
            RememberProjectsOfIdeasListener::new(scenes.clone()),
            transactions,
            Arc::new(InMemoryInbox::new(clock)),
        ),
        scenes,
    }
}

impl Wired {
    async fn a_scene_linked_to(&self, ideas: &[&str]) -> SceneId {
        let id = self
            .scenes
            .create(A_PROJECT, &Agent::Local)
            .await
            .expect("creating a scene should succeed")
            .id();

        for idea in ideas {
            self.scenes
                .link(&id.to_string(), idea, None, &Agent::Local)
                .await
                .expect("linking should succeed");
        }

        id
    }

    async fn ideas_of(&self, scene: SceneId) -> Vec<IdeaLink> {
        self.scenes
            .open(&scene.to_string())
            .await
            .expect("the scene should still be there")
            .ideas()
            .to_vec()
    }
}

fn captured(idea: &str, project: &str) -> Message {
    eventpublishing::published(
        CAPTURED,
        "idea",
        idea,
        2,
        json!({ "version": 0, "name": "CAPTURED", "project": project, "title": "An idea" }),
        &Agent::System,
        clock::at(1_000),
    )
}

fn discarded(idea: &str) -> Message {
    eventpublishing::published(
        DISCARDED,
        "idea",
        idea,
        2,
        json!({ "version": 0, "name": "DISCARDED" }),
        &Agent::System,
        clock::at(1_000),
    )
}

#[tokio::test]
async fn a_discarded_idea_is_unlinked_from_every_scene() {
    // given: a scene linked to two ideas
    let wired = a_workbench();
    let one = wired.a_scene_linked_to(&["idea_gone", "idea_kept"]).await;
    // and: another linked to one of them
    let other = wired.a_scene_linked_to(&["idea_gone"]).await;

    // when: that idea's discarding is heard
    wired
        .unlink
        .handle(&discarded("idea_gone"))
        .await
        .expect("unlinking should succeed");

    // then: the first keeps only the other idea
    assert_eq!(wired.ideas_of(one).await, vec![IdeaLink::from("idea_kept")]);
    // and: the second keeps none
    assert!(
        wired.ideas_of(other).await.is_empty(),
        "a link to an idea nobody kept is a reference to nothing"
    );
}

#[tokio::test]
async fn a_discarded_idea_takes_no_scene_with_it() {
    // given: a scene linked to an idea
    let wired = a_workbench();
    let scene = wired.a_scene_linked_to(&["idea_gone"]).await;

    // when: the idea's discarding is heard
    wired
        .unlink
        .handle(&discarded("idea_gone"))
        .await
        .expect("unlinking should succeed");

    // then: the scene is still there
    assert!(
        wired.scenes.open(&scene.to_string()).await.is_ok(),
        "ideas are disposable and scenes are the book: losing the idea drops the link, never the text"
    );
}

#[tokio::test]
async fn hearing_the_same_discard_twice_is_harmless() {
    // given: a scene linked to an idea
    let wired = a_workbench();
    wired.a_scene_linked_to(&["idea_gone"]).await;

    // then: hearing the idea's discarding twice succeeds both times
    for _ in 0..2 {
        wired
            .unlink
            .handle(&discarded("idea_gone"))
            .await
            .expect("a redelivery is not a failure");
    }
}

#[tokio::test]
async fn the_listener_hears_only_ideas_being_discarded() {
    // given: the listener
    let wired = a_workbench();

    // when: what it listens to is asked
    let heard: Vec<Subscription> = wired.unlink.listens_to();

    // then: it hears ideas being discarded
    assert!(heard.iter().any(|subscription| {
        subscription.covers(&RoutingKey::parse(DISCARDED).expect("a declared key is fine"))
    }));
    // and: nothing else
    assert_eq!(heard.len(), 1);
}

#[tokio::test]
async fn a_message_about_no_idea_at_all_is_refused() {
    // given: a message about no idea at all
    let wired = a_workbench();
    let nonsense = Message::opening(
        RoutingKey::parse(DISCARDED).expect("a declared routing key is fine"),
        json!({ "nothing": "useful" }),
        clock::at(1_000),
    );

    // then: hearing it fails
    assert!(
        wired.unlink.handle(&nonsense).await.is_err(),
        "a message the listener cannot act on belongs among the refusals, not silently dropped"
    );
}

impl Wired {
    async fn heard_captured(&self, idea: &str, project: &str) {
        self.remember
            .handle(&captured(idea, project))
            .await
            .expect("remembering should succeed");
    }

    async fn a_scene(&self) -> SceneId {
        self.a_scene_linked_to(&[]).await
    }

    async fn linked(&self, scene: SceneId, idea: &str) -> Result<(), ScenesError> {
        self.scenes
            .link(&scene.to_string(), idea, None, &Agent::Local)
            .await
            .map(|_| ())
    }
}

#[tokio::test]
async fn an_idea_of_another_project_is_not_there_for_a_scene() {
    // given: a scene of one project
    let wired = a_workbench();
    let scene = wired.a_scene().await;
    // and: an idea heard captured in another, its id known from elsewhere
    wired.heard_captured("idea_strange", "project_2").await;

    // when: it is linked to the scene
    let refused = wired.linked(scene, "idea_strange").await;

    // then: it is not there
    assert!(
        matches!(refused, Err(ScenesError::IdeaNotThere)),
        "a scene must not link an idea of another project, which is what let another project \
         learn where it appears"
    );
    // and: the scene links nothing
    assert!(wired.ideas_of(scene).await.is_empty());
}

#[tokio::test]
async fn an_idea_of_the_project_of_the_scene_or_not_heard_of_yet_is_linked() {
    // given: a scene of one project
    let wired = a_workbench();
    let scene = wired.a_scene().await;
    // and: an idea heard captured in that project
    wired.heard_captured("idea_own", A_PROJECT).await;

    // when: it and an idea not heard of yet are linked
    let own = wired.linked(scene, "idea_own").await;
    let fresh = wired.linked(scene, "idea_fresh").await;

    // then: both are
    assert!(own.is_ok(), "{own:?}");
    assert!(
        fresh.is_ok(),
        "an idea captured a moment ago may be linked before its capture reaches the scenes: \
         {fresh:?}"
    );
}

#[tokio::test]
async fn the_project_of_a_discarded_idea_is_forgotten() {
    // given: a scene of one project
    let wired = a_workbench();
    let scene = wired.a_scene().await;
    // and: an idea of another project, heard captured and then discarded
    wired.heard_captured("idea_gone", "project_2").await;
    wired
        .unlink
        .handle(&discarded("idea_gone"))
        .await
        .expect("unlinking should succeed");

    // when: it is linked to the scene
    let linking = wired.linked(scene, "idea_gone").await;

    // then: its project is no longer known to refuse it by
    assert!(
        !matches!(linking, Err(ScenesError::IdeaNotThere)),
        "nothing of a discarded idea, nor of a deleted project's ideas, stays with the scenes"
    );
}
