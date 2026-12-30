use async_trait::async_trait;
use inbox::KeptHandler;
use invitations_core::InvitationsCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueInvitationsListener;

/// The name the invitation catalog is rebuilt under.
pub const INVITATION_CATALOG: &str = "invitation-catalog";

/// The shape of the invitation catalog. Raise it with each change to what the catalog keeps,
/// so the catalog is rebuilt once the version runs.
pub const INVITATION_CATALOG_SHAPE: u32 = 0;

/// The invitation catalog rebuilt from the streams of the invitations.
pub struct InvitationCatalogRebuild {
    invitations: InvitationsCore,
}

impl InvitationCatalogRebuild {
    pub fn new(invitations: InvitationsCore) -> Self {
        Self { invitations }
    }
}

#[async_trait]
impl Rebuild for InvitationCatalogRebuild {
    fn named(&self) -> &'static str {
        INVITATION_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueInvitationsListener::NAME]
    }

    fn shape(&self) -> u32 {
        INVITATION_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.invitations.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .invitations
            .invitation_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .invitations
            .catalogued_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.invitations.recatalogue(id).await?)
    }
}
