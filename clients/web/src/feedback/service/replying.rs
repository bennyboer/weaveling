use feedback_contract::{
    AboutDTO, CommentBlockDTO, DraftFeedbackRequest, FeedbackCountDTO, FeedbackDTO,
    FeedbackKindDTO, RewriteFeedbackRequest, SubjectDTO,
};
use gloo_net::http::Request;

use crate::feedback::model::{CommentBlock, FeedbackId, Reply};
use crate::feedback::service::{FEEDBACK, SUBJECT};
use crate::http;
use crate::http::ApiError;

/// The replies on a piece given, oldest first.
pub async fn thread(root: &FeedbackId) -> Result<Vec<Reply>, ApiError> {
    let on = SubjectDTO::Feedback(root.to_string());
    let response = http::sent(Request::get(&format!("{FEEDBACK}/on?subjects={on}"))).await?;
    let told: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;

    told.into_iter().map(Reply::try_from).collect()
}

/// The replies asked for by their ids, as you find them: those not there for you any more are left out.
pub async fn replies(ids: &[FeedbackId]) -> Result<Vec<Reply>, ApiError> {
    let named = ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let response = http::sent(Request::get(&format!("{FEEDBACK}/pieces?ids={named}"))).await?;
    let told: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;

    told.into_iter().map(Reply::try_from).collect()
}

/// How many replies a piece given has.
pub async fn replies_counted(root: &FeedbackId) -> Result<u32, ApiError> {
    let on = SubjectDTO::Feedback(root.to_string());
    let response = http::sent(Request::get(&format!("{FEEDBACK}/counts?subjects={on}"))).await?;
    let told: Vec<FeedbackCountDTO> = http::parsed(response, SUBJECT).await?;

    Ok(told.first().map_or(0, |counted| counted.submitted))
}

/// Replies on a piece given, sent at once.
pub async fn reply(root: &FeedbackId, comment: &[CommentBlock]) -> Result<Reply, ApiError> {
    let payload = DraftFeedbackRequest {
        about: AboutDTO::Feedback {
            feedback: root.to_string(),
        },
        kind: FeedbackKindDTO::Comment,
        comment: comment.iter().map(CommentBlockDTO::from).collect(),
    };
    let response = http::sent_with(Request::post(FEEDBACK), &payload).await?;
    let replied: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    Reply::try_from(replied)
}

/// Rewrites what a reply of yours says.
pub async fn rewrite_reply(
    reply: &FeedbackId,
    comment: &[CommentBlock],
) -> Result<Reply, ApiError> {
    let payload = RewriteFeedbackRequest {
        comment: comment.iter().map(CommentBlockDTO::from).collect(),
    };
    let response = http::sent_with(
        Request::put(&format!("{FEEDBACK}/{reply}/comment")),
        &payload,
    )
    .await?;
    let rewritten: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    Reply::try_from(rewritten)
}
