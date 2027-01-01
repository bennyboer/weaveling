use access::InMemoryAccess;
use eventsourcing::{AccountId, Agent};
use ideas_contract::{RESTORED, TRASHED};
use messaging::{Message, RoutingKey};
use scenes_contract::{SceneDeletedDTO, SceneRestoredDTO, SceneTrashedDTO};
use serde::Serialize;
use serde_json::{Value, json};
use trash_core::{Kind, Listed, ProjectLink, TrashList, Within};

use crate::wiring::{PROJECT, Wired};

async fn hearing() -> Wired {
    crate::wiring::a_workbench(InMemoryAccess::new()).await
}

impl Wired {
    async fn hears(&self, message: Message) {
        self.listing
            .handle(&message)
            .await
            .expect("the listener should take this message");
    }

    async fn listed(&self) -> Vec<Listed> {
        self.list
            .in_project(
                &ProjectLink::from(PROJECT),
                Some(&AccountId::from("account_ada")),
                None,
                100,
            )
            .await
            .expect("listing should succeed")
    }
}

fn ada() -> Agent {
    Agent::Account(AccountId::from("account_ada"))
}

fn of_an_idea(routing: &str, version: u64, event: Value, agent: &Agent, at: i64) -> Message {
    eventpublishing::published_in_context(
        routing,
        "idea",
        "idea_1",
        version,
        event,
        json!({ "project": PROJECT }),
        agent,
        clock::at(at),
    )
}

fn idea_trashed(version: u64, agent: &Agent, at: i64) -> Message {
    of_an_idea(
        TRASHED,
        version,
        json!({
            "name": "TRASHED",
            "title": "The Loom",
            "until": clock::text::serialize(clock::at(at + 30_000)),
            "version": 1,
        }),
        agent,
        at,
    )
}

fn of_a_scene(routing: &str, payload: impl Serialize, at: i64) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        serde_json::to_value(payload).expect("a scene's message is plain data"),
        clock::at(at),
    )
}

fn scene_trashed(version: u64, at: i64) -> Message {
    of_a_scene(
        scenes_contract::TRASHED,
        SceneTrashedDTO {
            scene: "scene_1".to_owned(),
            project: PROJECT.to_owned(),
            title: "Chapter One".to_owned(),
            until: clock::text::serialize(clock::at(at + 30_000)),
            deleted_by: Some("account_ada".to_owned()),
            version,
        },
        at,
    )
}

#[tokio::test]
async fn it_listens_for_ideas_scenes_and_comments_going_into_the_trash_coming_back_and_being_deleted()
 {
    // when: what it listens to is asked
    let keys: Vec<String> = hearing()
        .await
        .listing
        .listens_to()
        .iter()
        .map(ToString::to_string)
        .collect();

    // then: it is each feature's trashing, restoring and deleting for good
    assert_eq!(
        keys,
        vec![
            TRASHED,
            RESTORED,
            ideas_contract::DELETED,
            scenes_contract::TRASHED,
            scenes_contract::RESTORED,
            scenes_contract::DELETED,
            comments_contract::TRASHED,
            comments_contract::RESTORED,
            comments_contract::DELETED,
            comments_contract::ERASED,
        ]
    );
}

#[tokio::test]
async fn an_idea_deleted_by_an_account_is_listed_with_its_title_who_deleted_it_and_until_when() {
    // given: the trash hearing
    let hearing = hearing().await;

    // when: an idea's trashing by ada is heard
    hearing.hears(idea_trashed(3, &ada(), 1_000)).await;

    // then: it is listed as told
    assert_eq!(
        hearing.listed().await,
        vec![Listed {
            kind: Kind::Idea,
            id: "idea_1".to_owned(),
            project: ProjectLink::from(PROJECT),
            title: "The Loom".to_owned(),
            deleted_by: Some(AccountId::from("account_ada")),
            trashed_at: clock::at(1_000),
            until: clock::at(31_000),
            private: false,
            taken_along: 0,
            within: None,
        }]
    );
}

#[tokio::test]
async fn an_idea_deleted_by_no_account_is_listed_without_one() {
    // given: the trash hearing
    let hearing = hearing().await;

    // when: an idea's trashing without accounts is heard
    hearing.hears(idea_trashed(3, &Agent::Local, 1_000)).await;

    // then: it is listed without who deleted it
    assert_eq!(hearing.listed().await[0].deleted_by, None);
}

#[tokio::test]
async fn an_idea_restored_or_deleted_leaves_the_list() {
    // given: an idea in the trash
    let hearing = hearing().await;
    hearing.hears(idea_trashed(3, &ada(), 1_000)).await;

    // when: its restoring is heard
    hearing
        .hears(of_an_idea(
            RESTORED,
            4,
            json!({ "name": "RESTORED", "version": 1 }),
            &ada(),
            2_000,
        ))
        .await;

    // then: it is not listed
    assert!(hearing.listed().await.is_empty());

    // when: it is trashed again and deleted for good
    hearing.hears(idea_trashed(5, &ada(), 3_000)).await;
    hearing
        .hears(of_an_idea(
            ideas_contract::DELETED,
            6,
            json!({ "name": "DELETED", "version": 1 }),
            &Agent::System,
            4_000,
        ))
        .await;
    // and: its trashing is heard again late
    hearing.hears(idea_trashed(5, &ada(), 3_000)).await;

    // then: it stays off the list
    assert!(hearing.listed().await.is_empty());
}

#[tokio::test]
async fn a_scene_is_listed_until_it_is_restored_or_deleted_for_good() {
    // given: the trash hearing
    let hearing = hearing().await;

    // when: a scene's trashing is heard
    hearing.hears(scene_trashed(4, 1_000)).await;

    // then: it is listed as the scenes feature told it, with who deleted it
    assert_eq!(
        hearing.listed().await,
        vec![Listed {
            kind: Kind::Scene,
            id: "scene_1".to_owned(),
            project: ProjectLink::from(PROJECT),
            title: "Chapter One".to_owned(),
            deleted_by: Some(AccountId::from("account_ada")),
            trashed_at: clock::at(1_000),
            until: clock::at(31_000),
            private: false,
            taken_along: 0,
            within: None,
        }]
    );

    // when: its restoring is heard
    hearing
        .hears(of_a_scene(
            scenes_contract::RESTORED,
            SceneRestoredDTO {
                scene: "scene_1".to_owned(),
                project: PROJECT.to_owned(),
                version: 5,
            },
            2_000,
        ))
        .await;

    // then: it is not listed
    assert!(hearing.listed().await.is_empty());

    // when: it is deleted again, then for good
    hearing.hears(scene_trashed(6, 3_000)).await;
    hearing
        .hears(of_a_scene(
            scenes_contract::DELETED,
            SceneDeletedDTO {
                scene: "scene_1".to_owned(),
            },
            4_000,
        ))
        .await;

    // then: it is not listed
    assert!(hearing.listed().await.is_empty());
}

#[tokio::test]
async fn an_idea_telling_not_its_project_is_refused() {
    // given: the trash hearing
    let hearing = hearing().await;

    // when: an idea's trashing without its project is heard
    let refused = hearing
        .listing
        .handle(&eventpublishing::published(
            TRASHED,
            "idea",
            "idea_1",
            3,
            json!({ "name": "TRASHED", "title": "The Loom", "until": "x", "version": 3 }),
            &ada(),
            clock::at(1_000),
        ))
        .await;

    // then: it is refused, so it is not lost silently
    assert!(refused.is_err());
}

fn of_a_comment(routing: &str, version: u64, event: Value, at: i64) -> Message {
    eventpublishing::published_in_context(
        routing,
        "comment",
        "comment_1",
        version,
        event,
        json!({ "project": PROJECT }),
        &ada(),
        clock::at(at),
    )
}

fn comment_trashed(version: u64, private: bool, at: i64) -> Message {
    of_a_comment(
        comments_contract::TRASHED,
        version,
        json!({
            "name": "TRASHED",
            "until": clock::text::serialize(clock::at(at + 30_000)),
            "title": "Which boats?",
            "on": "reading_copy:copy_1",
            "replies": 1,
            "private": private,
            "version": 1,
        }),
        at,
    )
}

#[tokio::test]
async fn a_comment_is_listed_with_what_else_it_was_until_it_is_restored() {
    // given: the trash hearing
    let hearing = hearing().await;

    // when: a comment's trashing by ada is heard
    hearing.hears(comment_trashed(3, false, 1_000)).await;

    // then: it is listed by what it said, with its copy and its replies
    assert_eq!(
        hearing.listed().await,
        vec![Listed {
            kind: Kind::Comment,
            id: "comment_1".to_owned(),
            project: ProjectLink::from(PROJECT),
            title: "Which boats?".to_owned(),
            deleted_by: Some(AccountId::from("account_ada")),
            trashed_at: clock::at(1_000),
            until: clock::at(31_000),
            private: false,
            taken_along: 1,
            within: Some(Within {
                kind: "reading_copy".to_owned(),
                id: "copy_1".to_owned(),
            }),
        }]
    );

    // when: its restoring is heard
    hearing
        .hears(of_a_comment(
            comments_contract::RESTORED,
            4,
            json!({ "name": "RESTORED", "version": 1 }),
            2_000,
        ))
        .await;

    // then: it is not listed
    assert!(hearing.listed().await.is_empty());
}

#[tokio::test]
async fn a_comment_deleted_for_good_or_erased_leaves_the_list_and_stays_off_it() {
    for (routing, name) in [
        (comments_contract::DELETED, "DELETED"),
        (comments_contract::ERASED, "ERASED"),
    ] {
        // given: a comment in the trash
        let hearing = hearing().await;
        hearing.hears(comment_trashed(3, false, 1_000)).await;

        // when: it is deleted for good or erased, and its trashing heard again late
        hearing
            .hears(of_a_comment(
                routing,
                4,
                json!({ "name": name, "version": 1 }),
                2_000,
            ))
            .await;
        hearing.hears(comment_trashed(3, false, 1_000)).await;

        // then: it is not listed
        assert!(hearing.listed().await.is_empty(), "{routing}");
    }
}

#[tokio::test]
async fn a_private_comment_is_listed_to_its_writer_alone() {
    // given: ada's private comment in the trash
    let hearing = hearing().await;
    hearing.hears(comment_trashed(3, true, 1_000)).await;

    // when: bea lists the trash
    let by_bea = hearing
        .list
        .in_project(
            &ProjectLink::from(PROJECT),
            Some(&AccountId::from("account_bea")),
            None,
            100,
        )
        .await
        .expect("listing should succeed");

    // then: she finds nothing, while ada finds it
    assert!(by_bea.is_empty());
    assert_eq!(hearing.listed().await.len(), 1);
}
