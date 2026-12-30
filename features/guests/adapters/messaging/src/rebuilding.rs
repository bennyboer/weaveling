use async_trait::async_trait;
use guests_core::GuestsCore;
use inbox::KeptHandler;
use rebuilds_support::{Failed, Rebuild};

use crate::{
    CatalogueGuestInvitationListener, CatalogueGuestListener, CatalogueKnownProjectGuestListener,
};

/// The name the list of the invitations is rebuilt under.
pub const GUEST_INVITATION_CATALOG: &str = "guest-invitation-catalog";

/// The shape of the list of the invitations. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const GUEST_INVITATION_CATALOG_SHAPE: u32 = 0;

/// The name the list of the guests who joined is rebuilt under.
pub const GUEST_CATALOG: &str = "guest-catalog";

/// The shape of the list of the guests who joined. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const GUEST_CATALOG_SHAPE: u32 = 0;

/// The name the list of the guests each project knows is rebuilt under.
pub const KNOWN_PROJECT_GUEST_CATALOG: &str = "known-project-guest-catalog";

/// The shape of the list of the guests each project knows. Raise it with each change to what the list keeps,
/// so the list is rebuilt once the version runs.
pub const KNOWN_PROJECT_GUEST_CATALOG_SHAPE: u32 = 0;

/// The list of the invitations rebuilt from the streams of the invitations.
pub struct GuestInvitationCatalogRebuild {
    guests: GuestsCore,
}

impl GuestInvitationCatalogRebuild {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Rebuild for GuestInvitationCatalogRebuild {
    fn named(&self) -> &'static str {
        GUEST_INVITATION_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueGuestInvitationListener::NAME]
    }

    fn shape(&self) -> u32 {
        GUEST_INVITATION_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.guests.catalogued_invitation_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .invitation_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .catalogued_invitation_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.guests.recatalogue_invitation(id).await?)
    }
}

/// The list of the guests who joined rebuilt from the streams of the guests.
pub struct GuestCatalogRebuild {
    guests: GuestsCore,
}

impl GuestCatalogRebuild {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Rebuild for GuestCatalogRebuild {
    fn named(&self) -> &'static str {
        GUEST_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueGuestListener::NAME]
    }

    fn shape(&self) -> u32 {
        GUEST_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.guests.catalogued_guest_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .guest_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .catalogued_guest_ids_after(after, usize::try_from(at_most).unwrap_or(usize::MAX))
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.guests.recatalogue_guest(id).await?)
    }
}

/// The list of the guests each project knows rebuilt from the streams of the known guests.
pub struct KnownProjectGuestCatalogRebuild {
    guests: GuestsCore,
}

impl KnownProjectGuestCatalogRebuild {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Rebuild for KnownProjectGuestCatalogRebuild {
    fn named(&self) -> &'static str {
        KNOWN_PROJECT_GUEST_CATALOG
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[CatalogueKnownProjectGuestListener::NAME]
    }

    fn shape(&self) -> u32 {
        KNOWN_PROJECT_GUEST_CATALOG_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.guests.catalogued_known_project_guest_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .known_project_guest_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(self
            .guests
            .catalogued_known_project_guest_ids_after(
                after,
                usize::try_from(at_most).unwrap_or(usize::MAX),
            )
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        Ok(self.guests.recatalogue_known_project_guest(id).await?)
    }
}
