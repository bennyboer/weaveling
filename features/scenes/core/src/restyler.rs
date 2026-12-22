use async_trait::async_trait;
use quotation::QuotationMarks;

use crate::{SceneId, ScenesError};

#[async_trait]
pub trait SceneRestyler: Send + Sync {
    /// Restyles the scene for a change of the project's quotation marks.
    /// A scene that already took this change or a newer one is left as it is.
    async fn restyle(
        &self,
        scene: SceneId,
        style: QuotationMarks,
        change: u64,
    ) -> Result<bool, ScenesError>;
}
