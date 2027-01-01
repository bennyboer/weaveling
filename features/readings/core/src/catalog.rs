use std::collections::{HashMap, HashSet};
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::{AccountId, Agent};
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::contents::{Block, Contents};
use crate::id::ReadingCopyId;
use crate::link::{ProjectLink, SceneLink, SectionLink};
use crate::reading_copies::Extent;
use crate::reading_copy::{ReadingCopy, Times};
use crate::reading_copy_name::ReadingCopyName;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("what the readings feature keeps could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// The work as its outline holds it: its title, the language it is written in, and its sections in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkOutline {
    pub title: String,
    /// The language tag the project's details name, if any.
    pub language: Option<String>,
    pub sections: Vec<OutlinedSection>,
}

impl WorkOutline {
    /// The outline without the scenes that lie in the trash, each section kept.
    pub fn leaving_out(mut self, in_the_trash: &HashSet<SceneLink>) -> Self {
        for section in &mut self.sections {
            section.scenes.retain(|scene| !in_the_trash.contains(scene));
        }

        self
    }

    /// Every scene the sections hold, in reading order.
    pub fn scenes(&self) -> Vec<SceneLink> {
        self.sections
            .iter()
            .flat_map(|section| section.scenes.iter().cloned())
            .collect()
    }
}

/// A section, how deep it is nested, and the scenes it holds in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinedSection {
    pub section: SectionLink,
    pub depth: u8,
    pub title: String,
    pub scenes: Vec<SceneLink>,
}

/// The outline of each project's work, the project's name as its title and the language its details name,
/// kept by the readings feature itself.
/// The outline, the title and the language come from different features or events, so each is kept at a version of its own.
/// Personal data: what the author wrote in titles.
/// `works` keeps each work's title, language and section titles.
/// A deleted work's tombstone, of the kind `work`, keeps only which project's work is gone, and since when.
/// Kept so that readers see the work's title and sections, and their browsers read it in its language.
/// Cleaned up: `readings-keep-work-titles` forgets a work once its project is deleted.
/// `readings-keep-outlines` forgets it once its outline is discarded.
/// Both lay a tombstone.
/// `forget-old-readings-tombstones` forgets old tombstones through the feature's `Tombstones`.
#[async_trait]
pub trait KnownWorks: Send + Sync {
    /// Keeps a work's sections, as the outline told them at a version.
    /// Sections older than the ones kept, or of a deleted project, are not kept.
    /// Returns whether they were.
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<bool, CatalogError>;

    /// Keeps a work's title, as the projects feature named the project at a version.
    /// A title older than the one kept, or of a deleted project, is not kept.
    /// Returns whether it was.
    async fn keep_title(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        title: &str,
        version: u64,
    ) -> Result<bool, CatalogError>;

    /// Keeps the language a work is written in, as the project's details named it at a version, or that they name none.
    /// A language older than the one kept, or of a deleted project, is not kept.
    /// Returns whether it was.
    async fn keep_language(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        language: Option<&str>,
        version: u64,
    ) -> Result<bool, CatalogError>;

    /// Forgets a deleted project's work, and lays a tombstone so a late outline or title does not bring it back.
    async fn forget_work(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// The work's title, language and sections.
    /// A work with a title but no outline yet has no sections, and one with an outline but no title yet has an empty title.
    /// A work with neither is not there.
    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<WorkOutline>, CatalogError>;
}

/// The text of each scene, kept by the readings feature itself.
/// A scene whose text is not kept yet is missing from what it answers.
/// Personal data: what the author wrote in each scene.
/// `scene_texts` keeps each scene's text.
/// `known_trash`, of the kind `scene`, keeps whether each scene lies in the trash, and the scene's version that was told at.
/// A deleted scene's tombstone, of the kind `scene`, keeps only that it is gone, and since when.
/// Kept so that readers can read the live work.
/// Cleaned up: `readings-keep-scene-texts` forgets a scene's text once the scene is deleted.
/// It lays a tombstone and forgets whether the scene lay in the trash.
/// A deleted project's scenes are deleted too, so their texts go the same way.
/// `forget-old-readings-tombstones` forgets old tombstones through the feature's `Tombstones`.
#[async_trait]
pub trait KnownSceneTexts: Send + Sync {
    /// Keeps a scene's text, read at its prose version.
    /// A text older than the one kept, or of a scene already deleted, is not kept.
    /// Returns whether it was.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        blocks: &[Block],
        version: u64,
    ) -> Result<bool, CatalogError>;

    /// Forgets a deleted scene's text, and lays a tombstone so a late text does not bring it back.
    async fn forget_scene(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Notes whether a scene lies in the trash, as told at the scene's version.
    /// What was told at an older version than the last, or of a scene already deleted, is not noted.
    /// Returns whether it was.
    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<bool, CatalogError>;

    async fn texts_of(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashMap<SceneLink, Vec<Block>>, CatalogError>;

    /// Returns those of the scenes asked about that lie in the trash.
    async fn in_the_trash_among(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashSet<SceneLink>, CatalogError>;
}

/// A reading copy as the list of its project's copies keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingCopySummary {
    pub copy: ReadingCopyId,
    pub project: ProjectLink,
    pub name: ReadingCopyName,
    pub made_by: Agent,
    pub made_at: OffsetDateTime,
    pub extent: Extent,
    pub times: Times,
}

impl ReadingCopySummary {
    pub fn of(copy: ReadingCopyId, standing: &ReadingCopy) -> Self {
        Self {
            copy,
            project: standing.project().clone(),
            name: standing.name().clone(),
            made_by: standing.made_by().clone(),
            made_at: standing.made_at(),
            extent: standing.extent(),
            times: standing.times(),
        }
    }
}

/// The reading copies of each project, kept by the readings feature from the copies' own events.
/// Personal data: each copy's name, and which account made it.
/// Kept so that a project's members can list its copies.
/// Cleaned up: `catalogue-reading-copy` forgets a copy once it is deleted.
/// A copy is deleted by hand, or by `delete-due-reading-copies` on its day of deletion.
/// `delete-reading-copies-of-deleted-project` deletes the copies of a deleted project.
/// A deleted account's copies stay, as they belong to their project.
/// `readings-forget-makers-of-deleted-accounts` forgets that the account made them.
#[async_trait]
pub trait ReadingCopyCatalog: Send + Sync {
    /// Keeps a copy as it stands now, in place of what was kept of it before.
    /// A copy kept already is written again, so a rebuild mends what went wrong.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &ReadingCopySummary,
    ) -> Result<(), CatalogError>;

    /// Forgets a deleted copy.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError>;

    /// Every copy of a project, the newest first.
    async fn copies_of(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<ReadingCopySummary>, CatalogError>;

    /// The ids of every reading copy kept that come after `after`, at most `at_most` of them,
    /// in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<ReadingCopyId>,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyId>, CatalogError>;

    /// How many reading copies are kept.
    async fn count(&self) -> Result<u64, CatalogError>;

    /// Every copy the account made.
    async fn made_by(&self, account: &AccountId) -> Result<Vec<ReadingCopyId>, CatalogError>;

    /// At most so many copies whose deletion has come by the moment, the earliest due first.
    async fn due_for_deletion(
        &self,
        at: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<ReadingCopyId>, CatalogError>;
}

/// What each reading copy holds, kept as the work stood when the copy was made.
/// It never changes, and goes once the copy is deleted.
/// Personal data: what the author wrote, as the copy holds it.
/// Kept so that readers can read the copy.
/// Cleaned up: it is forgotten in the same transaction that deletes the copy.
/// A copy is deleted by hand, or by `delete-due-reading-copies` on its day of deletion.
/// `delete-reading-copies-of-deleted-project` deletes the copies of a deleted project.
#[async_trait]
pub trait ReadingCopyContents: Send + Sync {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
        contents: &Contents,
    ) -> Result<(), CatalogError>;

    async fn contents_of(&self, copy: &ReadingCopyId) -> Result<Option<Contents>, CatalogError>;

    /// Every copy of a project that holds anything, as kept with the copy itself, so none is missed that the list has not heard of yet.
    async fn copies_of(&self, project: &ProjectLink) -> Result<Vec<ReadingCopyId>, CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<(), CatalogError>;
}
