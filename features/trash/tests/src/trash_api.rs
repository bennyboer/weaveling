use access::{InMemoryAccess, KnownAccess, Role};
use axum::http::StatusCode;
use axum_test::TestServer;
use eventsourcing::{AccountId, Agent, Version};
use transactions::{InMemoryTransactions, Transactions};
use trash_contract::TrashedDTO;
use trash_core::{Kind, Listed, ProjectLink, TrashList};

use crate::wiring::PROJECT;

fn a_thing(kind: Kind, id: &str, deleted_by: Option<&str>, at: i64) -> Listed {
    Listed {
        kind,
        id: id.to_owned(),
        project: ProjectLink::from(PROJECT),
        title: format!("The {id}"),
        deleted_by: deleted_by.map(str::to_owned),
        trashed_at: clock::at(at),
        until: clock::at(at + 30_000),
    }
}

/// A project ada may read and grace may not, with a scene and an idea in its trash.
async fn a_trash_only_ada_may_read() -> (TestServer, TestServer) {
    let access = InMemoryAccess::having_heard_of(&[PROJECT]);
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    access
        .remember_role(
            &mut transaction,
            PROJECT,
            &AccountId::from("account_ada"),
            Version::of(2),
            Some(Role::Reader),
            clock::at(1),
        )
        .await
        .expect("remembering should succeed");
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
    for (listed, version) in [
        (
            a_thing(Kind::Scene, "scene_1", Some("account_ada"), 1_000),
            3,
        ),
        (a_thing(Kind::Idea, "idea_1", None, 2_000), 2),
    ] {
        wired
            .list
            .put_in(&mut transaction, &listed, version)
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

    (as_account("account_ada"), as_account("account_grace"))
}

#[tokio::test]
async fn whoever_may_read_the_project_is_told_its_trash_the_newest_first() {
    // given: a trash ada may read
    let (ada, _) = a_trash_only_ada_may_read().await;

    // when: ada asks for it
    let response = ada.get(&format!("/trash?project={PROJECT}")).await;

    // then: the idea deleted last comes first, then the scene
    response.assert_status_ok();
    assert_eq!(
        response.json::<Vec<TrashedDTO>>(),
        vec![
            TrashedDTO {
                kind: trash_contract::kind::IDEA.to_owned(),
                id: "idea_1".to_owned(),
                title: "The idea_1".to_owned(),
                deleted_by: None,
                until: clock::text::serialize(clock::at(32_000)),
            },
            TrashedDTO {
                kind: trash_contract::kind::SCENE.to_owned(),
                id: "scene_1".to_owned(),
                title: "The scene_1".to_owned(),
                deleted_by: Some("account_ada".to_owned()),
                until: clock::text::serialize(clock::at(31_000)),
            },
        ]
    );
}

#[tokio::test]
async fn whoever_may_not_read_the_project_finds_no_trash_there() {
    // given: a trash grace may not read
    let (_, grace) = a_trash_only_ada_may_read().await;

    // when: grace asks for it
    let response = grace
        .get(&format!("/trash?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it is not found, as if there were no such project
    response.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn asking_without_a_project_is_a_bad_request() {
    // given: a trash
    let (ada, _) = a_trash_only_ada_may_read().await;

    // when: it is asked for without a project
    let response = ada.get("/trash").expect_failure().await;

    // then: it is a bad request
    response.assert_status_bad_request();
}
