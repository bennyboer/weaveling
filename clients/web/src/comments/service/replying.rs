use comments_contract::{
    AboutDTO, CommentCountDTO, CommentDTO, DraftCommentRequest, RewriteCommentRequest, SubjectDTO,
    VisibilityDTO,
};

use crate::comments::model::{CommentBlock, CommentId, Reply};
use crate::comments::service::{COMMENTS, SUBJECT};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

/// The replies on a piece given, oldest first.
pub async fn thread(root: &CommentId) -> Result<Vec<Reply>, ApiError> {
    let on = SubjectDTO::Comment(root.to_string());
    let told: Vec<CommentDTO> = http::got(&format!("{COMMENTS}/on?subjects={on}"), SUBJECT).await?;

    told.into_iter()
        .map(crate::comments::model::to_reply)
        .collect()
}

/// The replies asked for by their ids, as you find them: those not there for you any more are left out.
pub async fn replies(ids: &[CommentId]) -> Result<Vec<Reply>, ApiError> {
    let named = ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let told: Vec<CommentDTO> =
        http::got(&format!("{COMMENTS}/pieces?ids={named}"), SUBJECT).await?;

    told.into_iter()
        .map(crate::comments::model::to_reply)
        .collect()
}

/// How many replies a piece given has.
pub async fn replies_counted(root: &CommentId) -> Result<u32, ApiError> {
    let on = SubjectDTO::Comment(root.to_string());
    let told: Vec<CommentCountDTO> =
        http::got(&format!("{COMMENTS}/counts?subjects={on}"), SUBJECT).await?;

    Ok(told.first().map_or(0, |counted| counted.submitted))
}

/// Replies on a piece given, sent at once.
pub async fn reply(root: &CommentId, text: &[CommentBlock]) -> Result<Reply, ApiError> {
    let payload = DraftCommentRequest {
        about: AboutDTO::Comment {
            comment: root.to_string(),
        },
        visibility: VisibilityDTO::Members,
        text: text
            .iter()
            .map(crate::comments::model::to_comment_block_dto)
            .collect(),
    };
    let response = http::sent_with(Request::post(COMMENTS), &payload).await?;
    let replied: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_reply(replied)
}

/// Rewrites what a reply of yours says.
pub async fn rewrite_reply(reply: &CommentId, text: &[CommentBlock]) -> Result<Reply, ApiError> {
    let payload = RewriteCommentRequest {
        text: text
            .iter()
            .map(crate::comments::model::to_comment_block_dto)
            .collect(),
    };
    let response =
        http::sent_with(Request::put(&format!("{COMMENTS}/{reply}/text")), &payload).await?;
    let rewritten: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_reply(rewritten)
}
