use std::collections::HashSet;

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::ProjectsError;

/// What a feature keeps of the projects, as it heard it from them, and how it is forgotten.
///
/// Each part is a column of one row per project: the name and whether it is in the trash.
/// Each part keeps the version of the project it was heard at, so an older message heard late changes nothing.
/// A feature fills only the parts it reads; the others stay empty.
/// A feature that only needs to know which projects were deleted fills no part at all.
/// A deleted project's row is forgotten, and a tombstone is laid for it.
/// So nothing heard of that project later is kept again.
/// Personal data: `known_projects` keeps the names of projects.
/// `project_tombstones` keeps only ids and times.
/// Cleaned up: each feature's listener of the projects forgets a project once it is deleted.
/// Each feature's tombstones chore calls `forget_tombstones_laid_before` later.
#[async_trait]
pub trait KnownProjects: Send + Sync {
    /// Keeps the name a project goes by as of a version of it,
    /// unless a newer one is kept already or the project is forgotten.
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ProjectsError>;

    /// Keeps whether a project is in the trash as of a version of it,
    /// unless a newer state is kept already or the project is forgotten.
    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), ProjectsError>;

    /// Forgets everything kept of a deleted project, and lays a tombstone at the time it was deleted.
    /// A tombstone laid already keeps its time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ProjectsError>;

    /// Those of the projects asked for that were deleted, while their tombstones are kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError>;

    /// Whether a project was deleted, while its tombstone is kept.
    async fn is_deleted(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, ProjectsError> {
        Ok(!self.deleted_among(within, &[project]).await?.is_empty())
    }

    /// Forgets the tombstones laid before a time, the oldest first.
    /// It forgets no more than `at_most`, and answers how many it forgot.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError>;
}
