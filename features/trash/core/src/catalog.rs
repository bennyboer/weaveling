use std::error::Error;

use async_trait::async_trait;
use eventsourcing::AccountId;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::listed::{After, Kind, Listed, ProjectLink};

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the list of the trash could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The list's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: what the author wrote, as the title of each thing in the trash, and the account that deleted it.
/// `trash_list` keeps each scene, idea and comment put into the trash, with its project, title, who deleted it,
/// when and until when (`trashed_at`, `kept_until`), and the version of the thing it was told at.
/// Beside each are whether it is private, listed only to whoever deleted it, how many things went with it,
/// and where it lay (`within_kind`, `within_id`). A comment's title is the start of what it said.
/// The account that deleted a thing is kept no longer than the thing lies in the trash, at most 30 days:
/// a restoring or the deletion for good forgets it, so an account deleted meanwhile is not heard here.
/// A thing restored keeps only its version, so a late, older message cannot list it again.
/// A thing deleted for good leaves a tombstone of its kind, `scene`, `idea` or `comment`, in the feature's `tombstones` table.
/// Kept to list a project's trash.
/// Cleaned up: `list-the-trash` forgets a thing once it is deleted for good, by its feature's purge
/// or with its project, and lays a tombstone.
/// `forget-old-trash-tombstones` forgets old tombstones.
#[async_trait]
pub trait TrashList: Send + Sync {
    /// Lists a thing put into the trash as of its version; a version older than the one kept changes nothing.
    async fn put_in(
        &self,
        transaction: &mut Transaction,
        listed: &Listed,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Takes a restored thing off the list as of its version; a version older than the one kept changes nothing.
    async fn take_out(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        project: &ProjectLink,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Forgets a thing deleted for good, and lays its tombstone, so nothing told late lists it again.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        kind: Kind,
        id: &str,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// The things in the project's trash the viewer may see, the newest first, then by kind and id:
    /// a comment its writer alone saw only where the viewer deleted it, as only its writer can.
    /// It starts after the place given, if any, and lists at most as many as asked for.
    async fn in_project(
        &self,
        project: &ProjectLink,
        viewer: Option<&AccountId>,
        after: Option<&After>,
        at_most: usize,
    ) -> Result<Vec<Listed>, CatalogError>;
}
