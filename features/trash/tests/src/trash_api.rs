use access::{InMemoryAccess, KnownAccess, Role};
use axum::http::StatusCode;
use axum_test::TestServer;
use eventsourcing::{AccountId, Agent, Version};
use transactions::{InMemoryTransactions, Transactions};
use trash_contract::kind::{COMMENT, IDEA, SCENE};
use trash_contract::{PAGE, TrashPageDTO, TrashedCommentDTO, TrashedDTO};
use trash_core::{Kind, Listed, ProjectLink, TrashList, TrashedComment};

use crate::wiring::PROJECT;

fn a_thing(kind: Kind, id: &str, deleted_by: Option<&str>, at: i64) -> Listed {
    Listed {
        kind,
        id: id.to_owned(),
        project: ProjectLink::from(PROJECT),
        title: format!("The {id}"),
        deleted_by: deleted_by.map(AccountId::from),
        trashed_at: clock::at(at),
        until: clock::at(at + 30_000),
        comment: None,
    }
}

/// A project ada writes in, mary only reads and grace may not read, with a scene and an idea in its trash.
async fn a_trash_of_ada() -> Accounts {
    a_trash_of_ada_holding(&[
        (
            a_thing(Kind::Scene, "scene_1", Some("account_ada"), 1_000),
            3,
        ),
        (a_thing(Kind::Idea, "idea_1", None, 2_000), 2),
    ])
    .await
}

/// A project ada writes in, mary only reads and grace may not read, with the things given in its trash.
async fn a_trash_of_ada_holding(things: &[(Listed, u64)]) -> Accounts {
    let access = InMemoryAccess::having_heard_of(&[PROJECT]);
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for (account, role, version) in [
        ("account_ada", Role::Author, 2),
        ("account_mary", Role::Reader, 3),
    ] {
        access
            .remember_role(
                &mut transaction,
                PROJECT,
                &AccountId::from(account),
                Version::of(version),
                Some(role),
                clock::at(1),
            )
            .await
            .expect("remembering should succeed");
    }
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    let wired = crate::wiring::a_workbench(access).await;
    let mut transaction = wired
        .transactions
        .begin()
        .await
        .expect("beginning should succeed");
    for (listed, version) in things {
        wired
            .list
            .put_in(&mut transaction, listed, *version)
            .await
            .expect("putting in should succeed");
    }
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    let routes = wired.routes;
    let as_account = |account: &str| {
        TestServer::new(
            routes
                .clone()
                .served_as(Agent::Account(AccountId::from(account))),
        )
    };

    Accounts {
        ada: as_account("account_ada"),
        mary: as_account("account_mary"),
        grace: as_account("account_grace"),
    }
}

struct Accounts {
    ada: TestServer,
    mary: TestServer,
    grace: TestServer,
}

#[tokio::test]
async fn an_author_of_the_project_is_told_its_trash_the_newest_first() {
    // given: a trash of a project ada writes in
    let Accounts { ada, .. } = a_trash_of_ada().await;

    // when: ada asks for it
    let response = ada.get(&format!("/trash?project={PROJECT}")).await;

    // then: the idea deleted last comes first, then the scene
    response.assert_status_ok();
    assert_eq!(
        response.json::<TrashPageDTO>().trashed,
        vec![
            TrashedDTO {
                kind: IDEA.to_owned(),
                id: "idea_1".to_owned(),
                title: "The idea_1".to_owned(),
                deleted_by: None,
                until: clock::text::serialize(clock::at(32_000)),
                comment: None,
            },
            TrashedDTO {
                kind: SCENE.to_owned(),
                id: "scene_1".to_owned(),
                title: "The scene_1".to_owned(),
                deleted_by: Some("account_ada".to_owned()),
                until: clock::text::serialize(clock::at(31_000)),
                comment: None,
            },
        ]
    );
}

#[tokio::test]
async fn a_comment_is_told_with_what_else_it_was_and_a_private_one_to_its_writer_alone() {
    // given: a reply bea deleted, and a private comment of ada's, in the trash of a project both write in
    let reply = Listed {
        comment: Some(TrashedComment {
            reading_copy: Some("copy_1".to_owned()),
            reply: true,
            replies: 0,
            private: false,
        }),
        ..a_thing(Kind::Comment, "comment_1", Some("account_bea"), 1_000)
    };
    let private = Listed {
        comment: Some(TrashedComment {
            private: true,
            ..TrashedComment::default()
        }),
        ..a_thing(Kind::Comment, "comment_2", Some("account_mary"), 2_000)
    };
    let Accounts { ada, .. } = a_trash_of_ada_holding(&[(reply, 2), (private, 2)]).await;

    // when: ada asks for the trash
    let response = ada.get(&format!("/trash?project={PROJECT}")).await;

    // then: she is told the reply with what else it was, and not mary's private comment
    response.assert_status_ok();
    assert_eq!(
        response.json::<TrashPageDTO>().trashed,
        vec![TrashedDTO {
            kind: COMMENT.to_owned(),
            id: "comment_1".to_owned(),
            title: "The comment_1".to_owned(),
            deleted_by: Some("account_bea".to_owned()),
            until: clock::text::serialize(clock::at(31_000)),
            comment: Some(TrashedCommentDTO {
                reading_copy: Some("copy_1".to_owned()),
                reply: true,
                replies: 0,
                private: false,
            }),
        }]
    );
}

#[tokio::test]
async fn whoever_may_not_read_the_project_finds_no_trash_there() {
    // given: a trash of a project grace may not read
    let Accounts { grace, .. } = a_trash_of_ada().await;

    // when: grace asks for it
    let response = grace
        .get(&format!("/trash?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it is not found, as if there were no such project
    response.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_reader_of_the_project_is_refused_its_trash_as_not_an_author() {
    // given: a trash of a project mary only reads
    let Accounts { mary, .. } = a_trash_of_ada().await;

    // when: mary asks for it
    let response = mary
        .get(&format!("/trash?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: she is refused as not an author
    response.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        trash_contract::refused::NOT_AN_AUTHOR
    );
}

#[tokio::test]
async fn asking_without_a_project_is_a_bad_request() {
    // given: a trash
    let Accounts { ada, .. } = a_trash_of_ada().await;

    // when: it is asked for without a project
    let response = ada.get("/trash").expect_failure().await;

    // then: it is a bad request
    response.assert_status_bad_request();
}

#[tokio::test]
async fn a_trash_longer_than_a_page_is_told_page_by_page() {
    // given: a trash of ada's project holding one thing more than a page
    let ideas: Vec<(Listed, u64)> = (0..=PAGE)
        .map(|each| {
            let at = i64::try_from(each).expect("a page fits a moment");
            (a_thing(Kind::Idea, &format!("idea_{each}"), None, at), 2)
        })
        .collect();
    let Accounts { ada, .. } = a_trash_of_ada_holding(&ideas).await;

    // when: the first page is asked for, then the next one
    let first: TrashPageDTO = ada.get(&format!("/trash?project={PROJECT}")).await.json();
    let next = first
        .next
        .clone()
        .expect("a full page tells where the next starts");
    let second: TrashPageDTO = ada
        .get(&format!("/trash?project={PROJECT}&after={next}"))
        .await
        .json();

    // then: the first page is full and the second holds the oldest, with no page after it
    assert_eq!(first.trashed.len(), PAGE);
    assert_eq!(
        second
            .trashed
            .iter()
            .map(|told| told.id.as_str())
            .collect::<Vec<_>>(),
        vec!["idea_0"]
    );
    assert_eq!(second.next, None);
}

#[tokio::test]
async fn a_page_asked_after_something_that_is_no_place_in_a_trash_is_a_bad_request() {
    // given: a trash of ada's project
    let Accounts { ada, .. } = a_trash_of_ada().await;

    // when: a page is asked for after something that names no place
    let response = ada
        .get(&format!("/trash?project={PROJECT}&after=yesterday"))
        .expect_failure()
        .await;

    // then: it is a bad request
    response.assert_status_bad_request();
    assert_eq!(
        response.json::<serde_json::Value>()["type"],
        trash_contract::refused::AFTER_INVALID
    );
}
