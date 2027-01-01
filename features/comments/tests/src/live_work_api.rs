use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use comments_contract::{
    AboutDTO, CommentDTO, DraftCommentRequest, LiveWorkPlaceDTO, VisibilityDTO, refused,
};

use crate::for_the_readers_api::priya_reading;
use crate::support;
use crate::wiring;

fn on_the_loom(place: LiveWorkPlaceDTO) -> AboutDTO {
    AboutDTO::LiveWork {
        project: "project_loom".to_owned(),
        place,
    }
}

fn a_passage_of_the_harbour() -> AboutDTO {
    on_the_loom(LiveWorkPlaceDTO::Passage {
        scene: "scene_harbour".to_owned(),
        quote: "boats".to_owned(),
    })
}

async fn kept(
    server: &TestServer,
    about: AboutDTO,
    visibility: VisibilityDTO,
    said: &str,
) -> TestResponse {
    server
        .post("/comments")
        .json(&DraftCommentRequest {
            about,
            visibility,
            text: support::saying(said),
        })
        .await
}

async fn on_the_harbour(server: &TestServer) -> Vec<String> {
    let found = server
        .get("/comments/on?project=project_loom&places=scene:scene_harbour")
        .await;
    found.assert_status_ok();

    found
        .json::<Vec<CommentDTO>>()
        .into_iter()
        .map(|comment| comment.id)
        .collect()
}

#[tokio::test]
async fn a_member_keeps_a_comment_on_the_live_work_at_once_and_every_member_finds_it_there() {
    // given: otto, an author of the loom, and bea, a reader of it
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let bea = support::as_(&comments, "account_bea");

    // when: otto comments on a passage of the live harbour scene, and bea on the scene itself
    let by_otto = kept(
        &otto,
        a_passage_of_the_harbour(),
        VisibilityDTO::Members,
        "Which boats?",
    )
    .await;
    let by_bea = kept(
        &bea,
        on_the_loom(LiveWorkPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        }),
        VisibilityDTO::Members,
        "Lovely.",
    )
    .await;

    // then: both are kept at once, never drafts, on the live work as asked
    by_otto.assert_status(StatusCode::CREATED);
    by_bea.assert_status(StatusCode::CREATED);
    let by_otto = by_otto.json::<CommentDTO>();
    let by_bea = by_bea.json::<CommentDTO>();
    assert!(!by_otto.draft && !by_bea.draft);
    assert_eq!(by_otto.about, a_passage_of_the_harbour());
    // and: every member finds both on the harbour scene
    let ada = support::as_(&comments, "account_ada");
    for member in [&ada, &otto, &bea] {
        assert_eq!(
            on_the_harbour(member).await,
            [by_otto.id.clone(), by_bea.id.clone()]
        );
    }
}

#[tokio::test]
async fn a_comment_on_the_live_work_is_never_for_the_readers_and_one_for_its_writer_alone_is_theirs()
 {
    // given: otto, an author of the loom
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");

    // when: he comments on the live work for the readers, and for himself alone
    let for_readers = kept(
        &otto,
        a_passage_of_the_harbour(),
        VisibilityDTO::Readers,
        "Read this.",
    )
    .await;
    let for_himself = kept(
        &otto,
        a_passage_of_the_harbour(),
        VisibilityDTO::Private,
        "Fix later.",
    )
    .await;

    // then: the live work has no readers to write for
    for_readers.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&for_readers), refused::NO_READERS_THERE);
    // and: the one for himself alone is his alone
    for_himself.assert_status(StatusCode::CREATED);
    let for_himself = for_himself.json::<CommentDTO>();
    assert_eq!(on_the_harbour(&otto).await, [for_himself.id]);
    assert!(
        on_the_harbour(&support::as_(&comments, "account_ada"))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_guest_neither_comments_on_the_live_work_nor_finds_what_members_said_there() {
    // given: priya, a guest reading the loom's copy, and otto's comment on the live work
    let comments = priya_reading().await;
    let otto = support::as_(&comments, "account_otto");
    kept(
        &otto,
        a_passage_of_the_harbour(),
        VisibilityDTO::Members,
        "Which boats?",
    )
    .await
    .assert_status(StatusCode::CREATED);
    let priya = support::as_guest(&comments, "guest_priya");

    // when: she comments on the live work, and asks for its comments
    let hers = kept(
        &priya,
        a_passage_of_the_harbour(),
        VisibilityDTO::Members,
        "Mine.",
    )
    .await;
    let asked = priya
        .get("/comments/on?subjects=live_work:project_loom")
        .await;

    // then: neither is there for her
    hers.assert_status(StatusCode::NOT_FOUND);
    assert!(!asked.status_code().is_success());
}
