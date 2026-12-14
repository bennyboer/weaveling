use admitting::Caller::SignedIn;
use admitting::Routes;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::routing;
use blocks_contract::{BlockDTO, BlockRequest, BlocksDTO};

/// The blocks of the account signed in.
/// It is mounted on its own until the feature can be assembled with its storage.
pub fn router() -> Routes {
    Routes::new()
        .route("/blocks", routing::get(blocks).post(block), &[SignedIn])
        .route("/blocks/{block}", routing::delete(allow_again), &[SignedIn])
}

/// The blocks of the account signed in.
/// Nothing is kept yet, so there are none.
async fn blocks() -> Json<BlocksDTO> {
    // TODO G13b
    Json(BlocksDTO { blocks: Vec::new() })
}

/// Lifts a block of the account signed in, allowing again what it blocked.
/// Nothing is kept yet, so there is nothing to lift.
async fn allow_again(Path(_block): Path<String>) -> StatusCode {
    // TODO G13b
    StatusCode::NO_CONTENT
}

/// Blocks what the request names, from what it names, for the account signed in.
/// Nothing is kept yet, so it answers as if it were blocked anew.
async fn block(Json(asked): Json<BlockRequest>) -> (StatusCode, Json<BlockDTO>) {
    // TODO G13b
    (
        StatusCode::CREATED,
        Json(BlockDTO {
            id: "block_unkept".to_owned(),
            subject: asked.subject,
            subject_name: None,
            from: asked.from,
        }),
    )
}
