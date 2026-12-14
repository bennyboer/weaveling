use admitting::Caller::SignedIn;
use admitting::Routes;
use axum::Json;
use axum::http::StatusCode;
use axum::routing;
use blocks_contract::{BlockDTO, BlockRequest};

/// The blocks of the account signed in.
/// It is mounted on its own until the feature can be assembled with its storage.
pub fn router() -> Routes {
    Routes::new().route("/blocks", routing::post(block), &[SignedIn])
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
            from: asked.from,
        }),
    )
}
