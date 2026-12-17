use axum::http::StatusCode;
use feedback_contract::{
    AboutDTO, DraftFeedbackRequest, FeedbackCountDTO, FeedbackDTO, FeedbackKindDTO, refused,
};

use crate::support::{
    READING_COPY, a_passage, as_, drafted, feedback, on_the_copy, refusal, saying, submitting_on,
};

async fn remarked(
    server: &axum_test::TestServer,
    about: AboutDTO,
    said: &str,
) -> axum_test::TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            kind: FeedbackKindDTO::Remark,
            about,
            comment: saying(said),
        })
        .await
}

#[tokio::test]
async fn an_author_drafts_a_remark_and_submits_it_with_their_comments_each_kept_as_what_it_is() {
    // given: the feedback, and otto, an author of the loom
    let feedback = feedback().await;
    let otto = as_(&feedback, "account_otto");

    // when: he drafts a remark and a comment, and submits them together
    let remark = remarked(&otto, a_passage(), "Read this closely.").await;
    remark.assert_status(StatusCode::CREATED);
    let remark = remark.json::<FeedbackDTO>();
    let comment = drafted(&otto, a_passage(), saying("Too slow.")).await;
    submitting_on(&otto, READING_COPY).await.assert_status_ok();

    // then: the remark was drafted as one, the comment as a comment
    assert_eq!(remark.kind, FeedbackKindDTO::Remark);
    assert!(remark.draft);
    assert_eq!(comment.kind, FeedbackKindDTO::Comment);
    // and: both are given, each still what it is
    let given = on_the_copy(&otto).await;
    let kinds: Vec<(String, FeedbackKindDTO, bool)> = given
        .iter()
        .map(|piece| (piece.id.clone(), piece.kind, piece.draft))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (remark.id, FeedbackKindDTO::Remark, false),
            (comment.id, FeedbackKindDTO::Comment, false),
        ]
    );
    // and: the copy counts both as given, and only the comment as left to do
    let counted = otto
        .get(&format!(
            "/feedback/counts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<FeedbackCountDTO>>();
    assert_eq!((counted[0].submitted, counted[0].not_done), (2, 1));
}

#[tokio::test]
async fn a_remark_is_left_by_the_owners_and_authors_alone() {
    // given: the feedback, ada an owner and bea a reader of the loom
    let feedback = feedback().await;

    // when: each drafts a remark
    let by_ada = remarked(&as_(&feedback, "account_ada"), a_passage(), "Mine.").await;
    let by_bea = remarked(&as_(&feedback, "account_bea"), a_passage(), "Mine too.").await;

    // then: the owner's is drafted
    by_ada.assert_status(StatusCode::CREATED);
    // and: the reader's is refused, as she may give comments alone
    by_bea.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_bea), refused::REMARKED_BY_AUTHORS);
    assert_eq!(on_the_copy(&as_(&feedback, "account_bea")).await, vec![]);
}

#[tokio::test]
async fn a_reply_is_never_a_remark() {
    // given: a comment of ada's given on the copy
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");
    let given = drafted(&ada, a_passage(), saying("Slow.")).await;
    submitting_on(&ada, READING_COPY).await.assert_status_ok();

    // when: otto, an author, asks to remark on it as on a thread
    let replied = remarked(
        &as_(&feedback, "account_otto"),
        AboutDTO::Feedback { feedback: given.id },
        "Agreed.",
    )
    .await;

    // then: it is refused, as only a reading copy holds remarks
    replied.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&replied), refused::SUBJECT_UNKNOWN);
}
