use crate::rebuilds::model::{Rebuild, RebuildsSummary};
use crate::shared::networking::http::ApiError;

/// How the rebuild of every list stands.
pub async fn rebuilds() -> Result<Vec<Rebuild>, ApiError> {
    // TODO R3
    Ok(Vec::new())
}

/// How many lists are rebuilt now.
pub async fn summary() -> Result<RebuildsSummary, ApiError> {
    // TODO R3
    Ok(RebuildsSummary::default())
}

/// Asks for one list to be rebuilt from the start.
pub async fn rebuild(_listener: &str) -> Result<(), ApiError> {
    // TODO R7
    Ok(())
}
