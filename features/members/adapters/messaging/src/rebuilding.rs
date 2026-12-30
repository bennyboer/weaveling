use async_trait::async_trait;
use inbox::KeptHandler;
use members_core::MembersCore;
use rebuilds_support::{Failed, Rebuild};

use crate::CatalogueMembersListener;

/// The name the list of members is rebuilt under.
pub const MEMBER_CATALOG: &str = "member-catalog";

/// The shape of the list of members. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const MEMBER_CATALOG_SHAPE: u32 = 0;

/// The list of members rebuilt from the streams of the projects' members.
/// The accounts leaving and the pictures are copies the accounts feature tells, so they are not rebuilt here.
pub struct MemberCatalogRebuild {
    members: MembersCore,
}

impl MemberCatalogRebuild {
    pub fn new(members: MembersCore) -> Self {
        Self { members }
    }
}

#[async_trait]
impl Rebuild for MemberCatalogRebuild {
    fn named(&self) -> &'static str {
        MEMBER_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueMembersListener::NAME]
    }

    fn shape(&self) -> u32 {
        MEMBER_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.members.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .members
            .recorded_projects_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .members
            .catalogued_projects_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.members.recatalogue(id).await?)
    }
}
