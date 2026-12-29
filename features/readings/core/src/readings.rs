use std::collections::HashMap;
use std::sync::Arc;

use ::access::AccessAuthorizer;
use accounts_support::{AccountNames, KnownAccounts};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use clock::Clock;
use eventsourcing::{Agent, EventSourcingService, EventStore};
use guests_support::KnownGuestAccess;
use limits::{Limit, RateLimit, RateLimiter, Throttles};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::Transactions;

use crate::catalog::{
    BookOutline, KnownBooks, KnownSceneTexts, OutlinedSection, ReadingCopyCatalog,
    ReadingCopyContents,
};
use crate::contents::{Block, Contents, Part};
use crate::error::ReadingsError;
use crate::following::BookFollowers;
use crate::link::{ProjectLink, SceneLink};
use crate::reading_copy::{ReadingCopy, ReadingCopyEvent};

mod access;
mod guests;
mod names;
mod outlines;
pub(crate) mod reading_copies;
mod sweeping;
mod texts;

pub use outlines::ToldSection;

/// What readings keeps of its own: the reading copies' events, their list and their contents,
/// the followers it tells of changes, the tombstones of what died, and the transactions they are written in.
pub struct ReadingStores {
    pub events: Arc<dyn EventStore<ReadingCopyEvent>>,
    pub copies: Arc<dyn ReadingCopyCatalog>,
    pub reading_copy_contents: Arc<dyn ReadingCopyContents>,
    pub followers: Arc<dyn BookFollowers>,
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
    /// Counts the reading copies each account makes, so it waits once it made too many.
    pub throttles: Arc<dyn Throttles>,
}

/// What readings keeps from other features' messages: the outlines, the scenes' texts, the names of accounts,
/// the guests let in, and access.
pub struct Remembered {
    pub books: Arc<dyn KnownBooks>,
    pub scene_texts: Arc<dyn KnownSceneTexts>,
    pub accounts: AccountParts,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub access: AccessAuthorizer,
}

/// What readings keeps of the accounts: how it is written, and the names it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub names: Arc<dyn AccountNames>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part readings reads.
    pub fn of<T: KnownAccounts + AccountNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

#[derive(Clone)]
pub struct ReadingsCore {
    books: Arc<dyn KnownBooks>,
    scene_texts: Arc<dyn KnownSceneTexts>,
    copies: Arc<dyn ReadingCopyCatalog>,
    accounts: AccountParts,
    guest_access: Arc<dyn KnownGuestAccess>,
    reading_copy_contents: Arc<dyn ReadingCopyContents>,
    events: Arc<EventSourcingService<ReadingCopy>>,
    followers: Arc<dyn BookFollowers>,
    tombstones: Arc<dyn Tombstones>,
    transactions: Arc<dyn Transactions>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
    making: RateLimiter,
    copies_each_project: Limit,
}

impl ReadingsCore {
    pub fn new(
        stores: ReadingStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let ReadingStores {
            events,
            copies,
            reading_copy_contents,
            followers,
            tombstones,
            transactions,
            throttles,
        } = stores;
        let Remembered {
            books,
            scene_texts,
            accounts,
            guest_access,
            access,
        } = remembered;

        Self {
            books,
            scene_texts,
            copies,
            accounts,
            guest_access,
            reading_copy_contents,
            events: Arc::new(EventSourcingService::new(events, clock.clone())),
            followers,
            tombstones,
            transactions,
            access,
            authorizer,
            clock,
            making: RateLimiter::new(
                crate::readings::reading_copies::MAKING_READING_COPIES,
                crate::readings::reading_copies::MAKING_READING_COPIES_ALLOWED,
                throttles,
            ),
            copies_each_project: crate::readings::reading_copies::READING_COPIES_PER_PROJECT,
        }
    }

    /// Limits how many reading copies one project may have.
    pub fn keeping_reading_copies_each_project(self, most: usize) -> Self {
        Self {
            copies_each_project: self.copies_each_project.at_most(most),
            ..self
        }
    }

    /// Limits how many reading copies one account may make in each stretch of time.
    pub fn limiting_making(self, allowed: RateLimit) -> Self {
        Self {
            making: self.making.allowing(allowed),
            ..self
        }
    }

    /// The book as it is written now, put together from its outline and its scenes' text.
    /// It is there only for whoever may read the project.
    pub async fn live_book(&self, project: &str, agent: &Agent) -> Result<Contents, ReadingsError> {
        self.assert_may_read_project(project, agent).await?;

        self.work_as_it_is(ProjectLink::from(project)).await
    }

    /// The book's sections as it is written now, in reading order, without the text of any scene.
    /// It is there only for whoever may read the project.
    pub async fn live_outline(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Vec<OutlinedSection>, ReadingsError> {
        self.assert_may_read_project(project, agent).await?;

        let Some(outline) = self.books.outline_of(&ProjectLink::from(project)).await? else {
            return Err(ReadingsError::ProjectNotThere);
        };

        Ok(self.without_the_trash(outline).await?.sections)
    }

    /// The work as it is written now, for whoever already may read it.
    async fn work_as_it_is(&self, project: ProjectLink) -> Result<Contents, ReadingsError> {
        let Some(outline) = self.books.outline_of(&project).await? else {
            return Err(ReadingsError::ProjectNotThere);
        };
        let outline = self.without_the_trash(outline).await?;
        let texts = self.scene_texts.texts_of(&outline.scenes()).await?;

        Ok(put_together(project, outline, texts))
    }

    /// The outline without the scenes that lie in the trash, which the outline keeps so they come back to their place.
    async fn without_the_trash(&self, outline: BookOutline) -> Result<BookOutline, ReadingsError> {
        let in_the_trash = self
            .scene_texts
            .in_the_trash_among(&outline.scenes())
            .await?;

        Ok(outline.leaving_out(&in_the_trash))
    }

    /// Refuses an agent who may not read the project, to whom it is not there.
    pub(crate) async fn assert_may_read_project(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<(), ReadingsError> {
        if !self.may_read_project(project, agent).await? {
            return Err(ReadingsError::ProjectNotThere);
        }

        Ok(())
    }

    /// Whether the agent may read the project; to anyone else it is not there.
    pub(crate) async fn may_read_project(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<bool, ReadingsError> {
        Ok(matches!(
            self.authorizer
                .verdict(None, agent, Act::Read, project)
                .await?,
            Verdict::Allowed
        ))
    }
}

impl ReadingsCore {
    /// Whether the agent may follow a project's live book, as they may read it.
    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, ReadingsError> {
        self.may_read_project(project, agent).await
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of deleted scenes, of deleted projects' books, of accounts that left a project, of deleted accounts' names,
    /// and of deleted copies, which guests were let in to.
    /// Forgets whole the reading copies deleted before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_reading_copies(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ReadingsError> {
        Ok(self
            .events
            .forget_ended_before(&*self.transactions, before, at_most)
            .await?)
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ReadingsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guests_forgotten = self
                .guest_access
                .forget_guest_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(laid + access + guests_forgotten)
        })
    }
}

/// Lays the book out in reading order: each section, then the scenes it holds.
/// A scene whose text is not kept yet is there with no blocks, so whoever follows the book knows it holds it.
fn put_together(
    project: ProjectLink,
    outline: BookOutline,
    mut texts: HashMap<SceneLink, Vec<Block>>,
) -> Contents {
    let mut parts = Vec::new();
    for section in outline.sections {
        parts.push(Part::Section {
            section: section.section,
            depth: section.depth,
            title: section.title,
        });
        for scene in section.scenes {
            let blocks = texts.remove(&scene).unwrap_or_default();
            parts.push(Part::Scene { scene, blocks });
        }
    }

    Contents {
        project,
        title: outline.title,
        language: outline.language,
        parts,
    }
}
