use blocks_contract::{BlockRequest, BlockedDTO, BlockedFromDTO};
use gloo_net::http::Request;

use crate::http;
use crate::http::ApiError;

const BLOCKS: &str = "/api/blocks";
const PROJECT: &str = "project";

/// Blocks a project from inviting the account, or from sharing anything with it.
pub async fn block_inviting_by(project: &str) -> Result<(), ApiError> {
    let asked = BlockRequest {
        subject: BlockedDTO::Project(project.to_owned()),
        from: BlockedFromDTO::Inviting,
    };
    let response = http::sent_with(Request::post(BLOCKS), &asked).await?;

    http::checked(response, PROJECT).await.map(|_| ())
}
