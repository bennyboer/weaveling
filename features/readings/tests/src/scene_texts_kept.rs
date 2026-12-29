use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::Agent;
use messaging::{Message, RoutingKey};
use readings_catalog::InMemoryKnownSceneTexts;
use readings_core::{Block, Part, Run};
use scenes_contract::{
    BlockDTO, DELETED, MarksDTO, RESTORED, RunDTO, SceneDeletedDTO, SceneRestoredDTO,
    SceneTextStateDTO, SceneTrashedDTO, TEXT_STATE_CHANGED, TRASHED,
};

use crate::wiring::{Bench, Wired};

const KEEPING: &str = "readings-keep-scene-texts";

/// The readings around the sample outline, whose scenes' texts are kept as they are heard.
async fn a_workbench() -> Wired {
    let sample = Bench::sample(Arc::new(FixedClock::new(clock::at(1_700_000_000))));

    Bench {
        scene_texts: Arc::new(InMemoryKnownSceneTexts::new(sample.tombstones.clone())),
        ..sample
    }
    .wired()
    .await
}

/// The scenes of the book that have a text, each with it, in reading order.
async fn scenes(bench: &Wired) -> Vec<(String, Vec<Block>)> {
    bench
        .readings
        .live_book("project_loom", &Agent::Local)
        .await
        .expect("the book should be put together")
        .parts
        .into_iter()
        .filter_map(|part| match part {
            Part::Scene { scene, blocks } => {
                if blocks.is_empty() {
                    return None;
                }

                Some((scene.to_string(), blocks))
            }
            Part::Section { .. } => None,
        })
        .collect()
}

fn settled(scene: &str, words: &str, version: u64) -> Message {
    Message::opening(
        RoutingKey::parse(TEXT_STATE_CHANGED).expect("a declared key"),
        serde_json::to_value(SceneTextStateDTO {
            scene: scene.to_owned(),
            blocks: vec![BlockDTO::Paragraph {
                runs: vec![RunDTO::Text {
                    text: words.to_owned(),
                    marks: MarksDTO::default(),
                }],
            }],
            version,
        })
        .expect("a text is plain data"),
        clock::at(1_700_000_000),
    )
}

fn deleted(scene: &str) -> Message {
    Message::opening(
        RoutingKey::parse(DELETED).expect("a declared key"),
        serde_json::to_value(SceneDeletedDTO {
            scene: scene.to_owned(),
        })
        .expect("a deletion is plain data"),
        clock::at(1_700_000_000),
    )
}

fn trashed(scene: &str, version: u64) -> Message {
    Message::opening(
        RoutingKey::parse(TRASHED).expect("a declared key"),
        serde_json::to_value(SceneTrashedDTO {
            scene: scene.to_owned(),
            project: "project_loom".to_owned(),
            title: "The harbour".to_owned(),
            until: "2023-12-14T22:13:20Z".to_owned(),
            deleted_by: None,
            version,
        })
        .expect("a trashing is plain data"),
        clock::at(1_700_000_000),
    )
}

fn restored(scene: &str, version: u64) -> Message {
    Message::opening(
        RoutingKey::parse(RESTORED).expect("a declared key"),
        serde_json::to_value(SceneRestoredDTO {
            scene: scene.to_owned(),
            project: "project_loom".to_owned(),
            version,
        })
        .expect("a restoring is plain data"),
        clock::at(1_700_000_000),
    )
}

/// Every scene the book holds, with a text or not, in reading order.
async fn every_scene(bench: &Wired) -> Vec<String> {
    bench
        .readings
        .live_book("project_loom", &Agent::Local)
        .await
        .expect("the book should be put together")
        .parts
        .into_iter()
        .filter_map(|part| match part {
            Part::Scene { scene, .. } => Some(scene.to_string()),
            Part::Section { .. } => None,
        })
        .collect()
}

/// Every scene the book's outline holds, in reading order.
async fn every_scene_outlined(bench: &Wired) -> Vec<String> {
    bench
        .readings
        .live_outline("project_loom", &Agent::Local)
        .await
        .expect("the outline should be there")
        .into_iter()
        .flat_map(|section| section.scenes)
        .map(|scene| scene.to_string())
        .collect()
}

fn saying(words: &str) -> Vec<Block> {
    vec![Block::Paragraph(vec![Run::plain(words)])]
}

#[tokio::test]
async fn it_listens_for_settled_texts_the_trash_and_deletions() {
    // given: the listener
    let bench = a_workbench().await;

    // expect: it hears a scene's settled text, the trash and its deletion
    for routing in [TEXT_STATE_CHANGED, TRASHED, RESTORED, DELETED] {
        assert!(
            bench
                .listener(KEEPING)
                .hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
}

#[tokio::test]
async fn a_book_shows_the_texts_its_scenes_were_told_and_leaves_out_the_others() {
    // given: the listener
    let bench = a_workbench().await;

    // when: the texts of two of the book's three scenes are heard
    bench
        .told(settled("scene_harbour", "The boats came in.", 1))
        .await;
    bench.told(settled("scene_stalls", "Fresh today.", 1)).await;

    // then: those two are shown, in the book's order, and the third not yet
    assert_eq!(
        scenes(&bench).await,
        vec![
            ("scene_harbour".to_owned(), saying("The boats came in.")),
            ("scene_stalls".to_owned(), saying("Fresh today.")),
        ]
    );
}

#[tokio::test]
async fn a_scene_in_the_trash_is_left_out_of_the_book_until_it_is_restored() {
    // given: the listener, and a scene's text heard
    let bench = a_workbench().await;
    bench
        .told(settled("scene_harbour", "The boats came in.", 1))
        .await;

    // when: the scene goes into the trash
    bench.told(trashed("scene_harbour", 3)).await;

    // then: neither the book nor its outline holds it
    assert_eq!(
        every_scene(&bench).await,
        vec!["scene_wall", "scene_stalls"]
    );
    assert_eq!(
        every_scene_outlined(&bench).await,
        vec!["scene_wall", "scene_stalls"]
    );

    // when: it is restored
    bench.told(restored("scene_harbour", 4)).await;

    // then: it is back in its place, with its text
    assert_eq!(
        every_scene(&bench).await,
        vec!["scene_harbour", "scene_wall", "scene_stalls"]
    );
    assert_eq!(
        scenes(&bench).await,
        vec![("scene_harbour".to_owned(), saying("The boats came in."))]
    );
}

#[tokio::test]
async fn a_late_text_does_not_undo_a_newer_one() {
    // given: a scene's text heard at a version
    let bench = a_workbench().await;
    bench
        .told(settled("scene_harbour", "The boats came in at dawn.", 4))
        .await;

    // when: a text it was told earlier arrives late
    bench
        .told(settled("scene_harbour", "The boats came in.", 3))
        .await;

    // then: the newer text stands
    assert_eq!(
        scenes(&bench).await,
        vec![(
            "scene_harbour".to_owned(),
            saying("The boats came in at dawn.")
        )]
    );
}

#[tokio::test]
async fn a_deleted_scene_is_left_out_for_good() {
    // given: a scene's text heard
    let bench = a_workbench().await;
    bench
        .told(settled("scene_harbour", "The boats came in.", 1))
        .await;

    // when: the scene is deleted, and a text of it arrives late
    bench.told(deleted("scene_harbour")).await;
    bench.told(settled("scene_harbour", "Too late.", 9)).await;

    // then: the book shows it no more
    assert_eq!(scenes(&bench).await, vec![]);
}

#[tokio::test]
async fn texts_heard_together_keep_the_newest_of_each_scene_and_what_was_deleted_stays_gone() {
    // given: the listener
    let bench = a_workbench().await;

    // when: texts of two scenes, a newer text of the first and the second's deletion are heard together
    let answered = bench
        .listener(KEEPING)
        .handle_all(&[
            settled("scene_harbour", "The boats", 1),
            settled("scene_stalls", "Fresh today.", 1),
            settled("scene_harbour", "The boats came in.", 2),
            deleted("scene_stalls"),
        ])
        .await;

    // then: each was handled, the first scene shows its newest text, and the second none
    assert!(answered.iter().all(Result::is_ok));
    assert_eq!(
        scenes(&bench).await,
        vec![("scene_harbour".to_owned(), saying("The boats came in."))]
    );
}
