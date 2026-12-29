use std::sync::Arc;

use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{Agent, AggregateContext};
use live::testing::Subscriber;
use messaging::{Message, RoutingKey};
use projects_contract::context::PROJECT;
use readings_catalog::{InMemoryKnownBooks, InMemoryKnownSceneTexts};
use readings_core::{Block, Run, SceneLink, SectionLink, ToldSection};
use scenes_contract::{BlockDTO, MarksDTO, RunDTO, SceneTextStateDTO, TEXT_STATE_CHANGED};
use serde_json::{Value, json};

use crate::wiring::{Bench, Wired};

const THE_LOOM: &str = "project_loom";

struct Followed {
    wired: Wired,
    reader: Subscriber,
    _server: TestServer,
}

/// The readings keeping the books they hear of, and a reader following the loom's.
async fn a_book_followed() -> Followed {
    let sample = Bench::sample(Arc::new(FixedClock::new(clock::at(1_700_000_000))));
    let wired = Bench {
        books: Arc::new(InMemoryKnownBooks::new(sample.tombstones.clone())),
        scene_texts: Arc::new(InMemoryKnownSceneTexts::new(sample.tombstones.clone())),
        ..sample
    }
    .wired()
    .await;
    let server = wired.socket_as(Agent::Local);
    let mut reader = Subscriber::on(&server).await;
    reader
        .subscribe("book", "readings", &[("project", THE_LOOM)])
        .await;
    reader.following("book").await;

    Followed {
        wired,
        reader,
        _server: server,
    }
}

/// A scene's text as the scenes feature tells it, naming the scene's project.
fn settled(project: &str, scene: &str, words: &str, version: u64) -> Message {
    let mut payload = serde_json::to_value(SceneTextStateDTO {
        scene: scene.to_owned(),
        blocks: vec![BlockDTO::Paragraph {
            runs: vec![RunDTO::Text {
                text: words.to_owned(),
                marks: MarksDTO::default(),
            }],
        }],
        version,
    })
    .expect("a text is plain data");
    payload["context"] = AggregateContext::default().with(PROJECT, project).written();

    Message::opening(
        RoutingKey::parse(TEXT_STATE_CHANGED).expect("a declared key"),
        payload,
        clock::at(1_700_000_000),
    )
}

impl Followed {
    async fn hears(&self, message: Message) {
        self.wired.told(message).await;
    }

    async fn told(&mut self) -> Value {
        self.reader.frame().await["event"].clone()
    }
}

fn saying(words: &str) -> Value {
    json!([{ "kind": "paragraph", "runs": [
        { "kind": "text", "text": words, "marks": { "emphasis": false, "strong": false, "code": false, "link": null } }
    ] }])
}

#[tokio::test]
async fn the_text_of_a_scene_kept_is_told_to_whoever_follows_its_book() {
    // given: a reader following the book
    let mut followed = a_book_followed().await;

    // when: a scene of the book is told its text
    followed
        .hears(settled(THE_LOOM, "scene_harbour", "The boats came in.", 1))
        .await;

    // then: the reader is told the scene's text
    assert_eq!(
        followed.told().await,
        json!({ "kind": "text", "scene": "scene_harbour", "blocks": saying("The boats came in.") })
    );
}

#[tokio::test]
async fn the_sections_and_title_of_the_book_kept_are_told_to_whoever_follows_it() {
    // given: a reader following the book
    let mut followed = a_book_followed().await;

    // when: its sections are kept, a part under a chapter, and then its title
    followed
        .wired
        .readings
        .remember_outline(
            None,
            THE_LOOM,
            &[
                ToldSection {
                    section: SectionLink::from("section_morning"),
                    parent: None,
                    title: "Morning".to_owned(),
                    scenes: vec![SceneLink::from("scene_harbour")],
                },
                ToldSection {
                    section: SectionLink::from("section_market"),
                    parent: Some(SectionLink::from("section_morning")),
                    title: "The market".to_owned(),
                    scenes: vec![],
                },
            ],
            3,
        )
        .await
        .expect("keeping the outline should succeed");
    followed
        .wired
        .readings
        .remember_book_title(None, THE_LOOM, "The Loom", 1)
        .await
        .expect("keeping the title should succeed");

    // then: the reader is told the sections, each at its depth, and then the title
    assert_eq!(
        followed.told().await,
        json!({ "kind": "outline", "sections": [
            { "section": "section_morning", "depth": 0, "title": "Morning", "scenes": ["scene_harbour"] },
            { "section": "section_market", "depth": 1, "title": "The market", "scenes": [] },
        ] })
    );
    assert_eq!(
        followed.told().await,
        json!({ "kind": "title", "title": "The Loom" })
    );
}

#[tokio::test]
async fn the_sections_without_a_scene_put_in_the_trash_are_told_to_whoever_follows_the_book() {
    // given: a reader following a book whose section holds two scenes
    let mut followed = a_book_followed().await;
    followed
        .wired
        .readings
        .remember_outline(
            None,
            THE_LOOM,
            &[ToldSection {
                section: SectionLink::from("section_morning"),
                parent: None,
                title: "Morning".to_owned(),
                scenes: vec![
                    SceneLink::from("scene_harbour"),
                    SceneLink::from("scene_wall"),
                ],
            }],
            3,
        )
        .await
        .expect("keeping the outline should succeed");
    followed.told().await;

    // when: one of the scenes goes into the trash
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_harbour", true, 5)
        .await
        .expect("noting the trash should succeed");

    // then: the reader is told the section without it
    assert_eq!(
        followed.told().await,
        json!({ "kind": "outline", "sections": [
            { "section": "section_morning", "depth": 0, "title": "Morning", "scenes": ["scene_wall"] },
        ] })
    );
}

#[tokio::test]
async fn a_restored_scene_is_told_back_in_its_place_with_its_text() {
    // given: a reader following a book whose scene with a text lies in the trash
    let mut followed = a_book_followed().await;
    followed
        .wired
        .readings
        .remember_outline(
            None,
            THE_LOOM,
            &[ToldSection {
                section: SectionLink::from("section_morning"),
                parent: None,
                title: "Morning".to_owned(),
                scenes: vec![SceneLink::from("scene_harbour")],
            }],
            3,
        )
        .await
        .expect("keeping the outline should succeed");
    followed
        .hears(settled(THE_LOOM, "scene_harbour", "The boats came in.", 1))
        .await;
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_harbour", true, 5)
        .await
        .expect("noting the trash should succeed");
    followed.told().await;
    followed.told().await;
    followed.told().await;

    // when: the scene is restored
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_harbour", false, 6)
        .await
        .expect("noting the trash should succeed");

    // then: the reader is told the section with it, and then its text
    assert_eq!(
        followed.told().await,
        json!({ "kind": "outline", "sections": [
            { "section": "section_morning", "depth": 0, "title": "Morning", "scenes": ["scene_harbour"] },
        ] })
    );
    assert_eq!(
        followed.told().await,
        json!({ "kind": "text", "scene": "scene_harbour", "blocks": saying("The boats came in.") })
    );
}

#[tokio::test]
async fn a_scene_in_the_trash_tells_neither_its_text_nor_a_late_trashing() {
    // given: a reader following a book with two scenes, one of them restored
    let mut followed = a_book_followed().await;
    followed
        .wired
        .readings
        .remember_outline(
            None,
            THE_LOOM,
            &[ToldSection {
                section: SectionLink::from("section_morning"),
                parent: None,
                title: "Morning".to_owned(),
                scenes: vec![
                    SceneLink::from("scene_harbour"),
                    SceneLink::from("scene_wall"),
                ],
            }],
            3,
        )
        .await
        .expect("keeping the outline should succeed");
    followed.told().await;
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_wall", false, 6)
        .await
        .expect("noting the trash should succeed");
    followed.told().await;
    // and: another scene in the trash
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_harbour", true, 5)
        .await
        .expect("noting the trash should succeed");
    followed.told().await;

    // when: the first is told a late trashing, and the second a text
    followed
        .wired
        .readings
        .note_scene_trashing(None, THE_LOOM, "scene_wall", true, 5)
        .await
        .expect("noting the trash should succeed");
    followed
        .hears(settled(THE_LOOM, "scene_harbour", "The boats came in.", 1))
        .await;

    // then: the reader is told nothing
    followed.reader.nothing().await;
}

#[tokio::test]
async fn a_late_text_and_the_text_of_another_book_are_not_told() {
    // given: a reader following the book, told a scene's text
    let mut followed = a_book_followed().await;
    followed
        .hears(settled(
            THE_LOOM,
            "scene_harbour",
            "The boats came in at dawn.",
            4,
        ))
        .await;
    followed.told().await;

    // when: an older text of it arrives late, and a scene of another book is told its text
    followed
        .hears(settled(THE_LOOM, "scene_harbour", "The boats came in.", 3))
        .await;
    followed
        .hears(settled("project_other", "scene_elsewhere", "Far away.", 1))
        .await;

    // then: the reader is told nothing more
    followed.reader.nothing().await;
}

#[tokio::test]
async fn a_text_whose_project_is_not_named_is_kept_but_told_to_nobody() {
    // given: a reader following the book
    let mut followed = a_book_followed().await;

    // when: a scene's text is kept without its project
    followed
        .wired
        .readings
        .remember_scene_text(
            None,
            None,
            "scene_harbour",
            &[Block::Paragraph(vec![Run::plain("The boats came in.")])],
            1,
        )
        .await
        .expect("keeping the text should succeed");

    // then: the reader is told nothing
    followed.reader.nothing().await;
}
