use feedback_contract::{
    AboutDTO, DraftFeedbackRequest, FeedbackCountDTO, FeedbackDTO, RewriteFeedbackRequest,
    SubjectDTO, VisibilityDTO,
};

use crate::feedback::model::{CommentBlock, FeedbackId, Reply};
use crate::feedback::service::{FEEDBACK, SUBJECT};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

/// The replies on a piece given, oldest first.
pub async fn thread(root: &FeedbackId) -> Result<Vec<Reply>, ApiError> {
    let on = SubjectDTO::Feedback(root.to_string());
    let told: Vec<FeedbackDTO> =
        http::got(&format!("{FEEDBACK}/on?subjects={on}"), SUBJECT).await?;

    told.into_iter()
        .map(crate::feedback::model::to_reply)
        .collect()
}

/// The replies asked for by their ids, as you find them: those not there for you any more are left out.
pub async fn replies(ids: &[FeedbackId]) -> Result<Vec<Reply>, ApiError> {
    let named = ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let told: Vec<FeedbackDTO> =
        http::got(&format!("{FEEDBACK}/pieces?ids={named}"), SUBJECT).await?;

    told.into_iter()
        .map(crate::feedback::model::to_reply)
        .collect()
}

/// How many replies a piece given has.
pub async fn replies_counted(root: &FeedbackId) -> Result<u32, ApiError> {
    let on = SubjectDTO::Feedback(root.to_string());
    let told: Vec<FeedbackCountDTO> =
        http::got(&format!("{FEEDBACK}/counts?subjects={on}"), SUBJECT).await?;

    Ok(told.first().map_or(0, |counted| counted.submitted))
}

/// Replies on a piece given, sent at once.
pub async fn reply(root: &FeedbackId, comment: &[CommentBlock]) -> Result<Reply, ApiError> {
    let payload = DraftFeedbackRequest {
        about: AboutDTO::Feedback {
            feedback: root.to_string(),
        },
        visibility: VisibilityDTO::Members,
        comment: comment
            .iter()
            .map(crate::feedback::model::to_comment_block_dto)
            .collect(),
    };
    let response = http::sent_with(Request::post(FEEDBACK), &payload).await?;
    let replied: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    crate::feedback::model::to_reply(replied)
}

/// Rewrites what a reply of yours says.
pub async fn rewrite_reply(
    reply: &FeedbackId,
    comment: &[CommentBlock],
) -> Result<Reply, ApiError> {
    let payload = RewriteFeedbackRequest {
        comment: comment
            .iter()
            .map(crate::feedback::model::to_comment_block_dto)
            .collect(),
    };
    let response = http::sent_with(
        Request::put(&format!("{FEEDBACK}/{reply}/comment")),
        &payload,
    )
    .await?;
    let rewritten: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    crate::feedback::model::to_reply(rewritten)
}
