use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use comments_contract::{
    AboutDTO, CommentBlockDTO, CommentDTO, CommentRunDTO, DraftCommentRequest, ReadingCopyPlaceDTO,
};
use eventsourcing::{AccountId, Agent, GuestId};
use serde_json::Value;

use crate::wiring::Fed;

pub const READING_COPY: &str = "copy_loom";

/// When the tests' clock stands, unless a test moves it.
pub const NOW: i64 = 1_700_000_000;

/// A copy of the loom project that closes a day after `NOW`.
pub const CLOSING_COPY: &str = "copy_closing";

/// The routes as an account calls them, letting nothing settle: what is written is not yet in the catalog.
pub fn unsettled_as(comments: &Fed, account: &str) -> TestServer {
    TestServer::new(comments.unsettled_as(Agent::Account(AccountId::from(account))))
}

/// The routes as an account calls them, letting the feature settle around each request.
pub fn as_(comments: &Fed, account: &str) -> TestServer {
    TestServer::new(comments.settled_as(Agent::Account(AccountId::from(account))))
}

/// The routes as a guest calls them, letting the feature settle, as `as_` does for an account.
pub fn as_guest(comments: &Fed, guest: &str) -> TestServer {
    TestServer::new(comments.settled_as(Agent::Guest(GuestId::from(guest))))
}

/// The live socket an account follows the comments on.
pub fn socket_as(comments: &Fed, account: &str) -> TestServer {
    TestServer::builder()
        .http_transport()
        .build(comments.settled_as(Agent::Account(AccountId::from(account))))
}

pub fn in_the_copy(place: ReadingCopyPlaceDTO) -> AboutDTO {
    AboutDTO::ReadingCopy {
        reading_copy: READING_COPY.to_owned(),
        place,
    }
}

pub fn a_passage() -> AboutDTO {
    in_the_copy(ReadingCopyPlaceDTO::Passage {
        scene: "scene_harbour".to_owned(),
        block_path: vec![0],
        from: 4,
        to: 9,
        quote: "boats".to_owned(),
    })
}

/// A comment of one plain paragraph.
pub fn saying(text: &str) -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![CommentRunDTO::Text {
            text: text.to_owned(),
            emphasis: false,
            strong: false,
            link: None,
        }],
    }]
}

pub async fn drafted(
    server: &TestServer,
    about: AboutDTO,
    text: Vec<CommentBlockDTO>,
) -> CommentDTO {
    let response = server
        .post("/comments")
        .json(&DraftCommentRequest {
            about,
            visibility: comments_contract::VisibilityDTO::Members,
            text,
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<CommentDTO>()
}

/// What one sees on the copy: everyone's comments submitted, then one's own drafts, as the reading view asks for both.
pub async fn on_the_copy(server: &TestServer) -> Vec<CommentDTO> {
    let mut seen = Vec::new();
    for asked in [
        format!("/comments/on?subjects=reading_copy:{READING_COPY}"),
        format!("/comments/drafts?subjects=reading_copy:{READING_COPY}"),
    ] {
        let response = server.get(&asked).await;
        response.assert_status_ok();
        seen.extend(response.json::<Vec<CommentDTO>>());
    }

    seen
}

/// Deletes a piece for good, as its writer or an owner: into the trash, then purged from it.
pub async fn deleted_for_good(server: &TestServer, piece: &str) {
    server
        .delete(&format!("/comments/{piece}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    server
        .post(&format!("/comments/{piece}/purge"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
}

pub fn refusal(response: &TestResponse) -> Value {
    response.json::<Value>()["type"].clone()
}

/// Submits one's drafts on a copy together, as the client does: by the ids of the drafts it shows.
pub async fn submitting_on(server: &TestServer, copy: &str) -> TestResponse {
    let drafts = server
        .get(&format!("/comments/drafts?subjects=reading_copy:{copy}"))
        .await
        .json::<Vec<CommentDTO>>();

    server
        .post("/comments/submitted")
        .json(&comments_contract::SubmitDraftsRequest {
            drafts: drafts.into_iter().map(|draft| draft.id).collect(),
        })
        .await
}
