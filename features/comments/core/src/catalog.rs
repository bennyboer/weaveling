use std::collections::{HashMap, HashSet};
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::{AccountId, Agent, GuestId};
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::about::{About, Subject};
use crate::comment::{CommentText, Mentioned};
use crate::comments::{Asked, Counted, Page, Pending, Status};
use crate::id::CommentId;
use crate::link::{KnownProjectGuestLink, ProjectLink, ReadingCopyLink, SceneLink, SectionLink};
use crate::piece::Visibility;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("what the comments feature keeps could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Who watches what, as the accounts chose, so whoever watches a subject is found to be told of comments given on it.
/// Kept from each account's watches as they stand, by the listener of their events.
/// Personal data: `watches` keeps which account watches which subject.
#[async_trait]
pub trait WatchCatalog: Send + Sync {
    /// Keeps what the account watches as its watches now stand, in place of what was kept for it before.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        watched: &[Subject],
    ) -> Result<(), CatalogError>;

    /// The accounts that watch the subject, in no order.
    async fn watchers_of(&self, subject: &Subject) -> Result<Vec<AccountId>, CatalogError>;

    /// The accounts that watch anything, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<AccountId>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, CatalogError>;

    /// How many accounts watch anything.
    async fn count(&self) -> Result<u64, CatalogError>;
}

/// A reading copy as the comments feature heard of it from the readings:
/// the project it was made of, and until when it is open for comments, none for no end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownReadingCopy {
    pub project: ProjectLink,
    pub open_until: Option<OffsetDateTime>,
}

impl KnownReadingCopy {
    /// A copy as the readings' opening of it tells it.
    pub fn of(opening: readings_support::Opening) -> Self {
        Self {
            project: ProjectLink::from(opening.project),
            open_until: opening.open_until,
        }
    }

    /// Whether comments may still be given on it at that time.
    pub fn is_open_at(&self, at: OffsetDateTime) -> bool {
        self.open_until.is_none_or(|until| at < until)
    }
}

/// A reading copy closed, and the time it closed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedReadingCopy {
    pub copy: ReadingCopyLink,
    pub closed_at: OffsetDateTime,
}

/// Which closed reading copies had their drafts dropped, and at which closing.
/// What the feature heard of the copies themselves is kept by readings-support, in `known_reading_copies`.
/// Personal data: none.
/// `reading_copy_drafts_dropped` keeps, for each copy, the time it closed at when its drafts were dropped.
/// A copy extended closes at another time, so its drafts are due to be dropped again once it closes again.
/// Cleaned up: `comments-remember-reading-copies` forgets a copy's row once the copy is deleted.
#[async_trait]
pub trait DraftsDropped: Send + Sync {
    /// Some of the copies closed by a time whose drafts are not dropped at their closing yet, the earliest closed first,
    /// no more than asked.
    async fn closed_with_drafts_left(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<ClosedReadingCopy>, CatalogError>;

    /// Keeps that a closed copy's drafts were dropped at the closing it was found closed at.
    /// A copy deleted meanwhile keeps nothing.
    async fn mark_drafts_dropped(
        &self,
        transaction: &mut Transaction,
        closed: &ClosedReadingCopy,
    ) -> Result<(), CatalogError>;

    /// Forgets what is kept of a deleted copy's drafts dropped.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyLink,
    ) -> Result<(), CatalogError>;
}

/// A draft begun on a reading copy the comments have not heard of yet, as whoever wrote it began it:
/// what it is about, what it is, what it says, and who wrote it when. Once the copy is heard of,
/// it becomes an ordinary draft where it fits the copy, or is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDraft {
    pub id: CommentId,
    pub about: About,
    pub visibility: Visibility,
    pub text: CommentText,
    pub written_by: Agent,
    pub written_at: OffsetDateTime,
}

impl PendingDraft {
    /// The reading copy it waits on; none for a draft about anything else, which never waits.
    pub fn reading_copy(&self) -> Option<ReadingCopyLink> {
        match self.about.subject() {
            Subject::ReadingCopy(reading_copy) => Some(reading_copy),
            Subject::Comment(_) => None,
        }
    }
}

/// The drafts begun on a reading copy the comments have not heard of yet, as a copy just made is heard of a moment later.
/// Each is kept in the transaction it is begun in, so the copy, once heard of, finds it.
/// Personal data: `pending_drafts` keeps what someone wrote, and the account that wrote it.
/// Kept so that whoever begins comments on a copy just made keeps it while the copy is not heard of yet.
/// Cleaned up: a draft is forgotten once its copy is heard of, as it becomes an ordinary draft or is dropped,
/// and once its copy is deleted. `settle-pending-drafts` forgets one whose copy was not heard of within an hour.
#[async_trait]
pub trait PendingDraftCatalog: Send + Sync {
    /// Keeps a draft until its copy is heard of.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        draft: &PendingDraft,
    ) -> Result<(), CatalogError>;

    /// Forgets a draft, answering whether it was kept, so only one of those settling it at once goes on.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        draft: &CommentId,
    ) -> Result<bool, CatalogError>;

    /// The draft kept under an id, if one waits on its copy.
    async fn found(&self, draft: &CommentId) -> Result<Option<PendingDraft>, CatalogError>;

    /// The drafts waiting on a copy, oldest first, read in the transaction the copy is heard of in.
    async fn waiting_on(
        &self,
        transaction: &mut Transaction,
        reading_copy: &ReadingCopyLink,
    ) -> Result<Vec<PendingDraft>, CatalogError>;

    /// The drafts begun before a time, oldest first, no more than asked.
    async fn begun_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<PendingDraft>, CatalogError>;
}

/// The names guests without an account go by, as the guests told them, so comments name them.
/// A name told at an older version of the guest than the one kept changes nothing, whatever the order the messages come in.
/// Where a guest may give and see comments are the [guest access](guests_support::KnownGuestAccess)'s to tell.
/// A guest forgotten leaves a tombstone, so a late name does not bring theirs back. A guest without an account
/// never joins again under the same id, so the tombstone needs no time of its own to tell a late name from a new one.
/// Personal data: `guest_names` keeps the name each guest without an account goes by.
/// A guest's tombstone, of the kind `guest`, among the feature's own, keeps only their id and a time.
/// Kept so that comments name the guest who gave it.
/// Cleaned up: `comments-remember-guest-names` forgets a name once the guests forget the guest.
/// `forget-old-comments-tombstones` forgets the tombstone later.
#[async_trait]
pub trait KnownGuests: Send + Sync {
    /// Keeps the name a guest goes by from a version of the guest on.
    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// The names of the guests asked for, where they are known.
    async fn names_of(&self, guests: &[GuestId]) -> Result<HashMap<GuestId, String>, CatalogError>;

    /// Forgets the name a guest went by, as the guests forgot them, and lays a tombstone at a time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;
}

/// A section of a work as its outline holds it, in reading order: how deep it lies, and the scenes attached to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinedSection {
    pub section: SectionLink,
    pub depth: u8,
    pub scenes: Vec<SceneLink>,
}

/// The sections of each project's work, as the outline told them, so comments can be narrowed to a section
/// and everything within it. A copy's scenes and sections keep the ids of those they came from, so the
/// work's outline as it reads now narrows the comments in every copy too.
/// An outline told at an older version than the one kept changes nothing, whatever the order the messages come in.
/// A discarded outline is kept as one without sections, at the version it was discarded at, so a late outline
/// does not bring its sections back.
/// Personal data: none. `outlines` keeps only the ids of sections and scenes, how deep each section lies, and a version.
/// Kept so that comments can be narrowed to a section of the work.
/// Cleaned up: `comments-keep-outlines` empties a work's outline once it is discarded.
#[async_trait]
pub trait KnownOutlines: Send + Sync {
    /// Keeps a work's sections, in reading order, as the outline told them at a version.
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<(), CatalogError>;

    /// The work's sections in reading order; none where no outline was told, or it was discarded.
    async fn outline_of(&self, project: &ProjectLink)
    -> Result<Vec<OutlinedSection>, CatalogError>;
}

/// Whom their project knows the guests as, and whether they consent there to be told of mentions by mail,
/// as the guests told it, so comments offers and lets be mentioned only a guest who does.
/// What is told is ordered by since when they are known and then by the version of whom they are known as,
/// so an older word changes nothing, whatever the order the messages come in.
/// Whom a project knows is drawn from the project and who they are, so someone forgotten is known by the same id
/// once they join again, their versions counted from the start: since when they are known tells the two apart.
/// Their tombstone holds when they were forgotten, and only what is told of them as known since later counts.
/// Personal data: an id drawn from the guest's address or account, never the address itself.
/// `known_project_guests` keeps that id, and whether they consent to mentions by mail.
/// `known_project_guest_guests` keeps the guests they joined as, and those let go of,
/// with since when and at which version of whom they are known as.
/// Their tombstone, of kind `known-project-guest` among the feature's tombstones, keeps only an id and a time.
/// Kept so that only a guest who consents is offered for mentions.
/// Cleaned up: `comments-remember-known-project-guests` follows the guests.
/// It marks a guest who left as let go of, so a late word of their joining does not bring them back,
/// and forgets whom the guests forget, with every guest they joined as.
/// `forget-old-comments-tombstones` forgets the tombstone later.
#[async_trait]
pub trait KnownProjectGuests: Send + Sync {
    /// Keeps that a guest joined as whom their project knows, as told of them as known since a time and at a version,
    /// unless something newer was told of the guest.
    async fn keep_joined_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Keeps whether whom a project knows consents to be told of mentions by mail,
    /// as told of them as known since a time and at a version.
    async fn keep_consent_to_mentions(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        consents: bool,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Lets go of a guest who left whom their project knows, as told of them as known since a time and at a version,
    /// unless something newer was told of the guest; a late word of their joining does not bring them back.
    async fn let_go_of_guest(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        guest: &GuestId,
        known_since: OffsetDateTime,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Forgets whom a project knows, with every guest they joined as, and lays a tombstone at a time.
    /// What is told of them as known since later, once they joined again, stays.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Those of the guests asked for whom their project knows as consenting to be told of mentions by mail.
    async fn told_of_mentions_among(
        &self,
        guests: &[GuestId],
    ) -> Result<HashSet<GuestId>, CatalogError>;
}

/// What a writer who is gone, an account deleted or a guest forgotten, asked to be done with the comments they submitted:
/// erase them, or keep them naming nobody. Their drafts are dropped either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithTheirComments {
    Erase,
    Keep,
}

/// A comment as the catalog keeps it, to be found and counted:
/// its project and what it is about, what it says, who wrote it and when, and how far it was worked through.
/// A piece erased keeps its place but says nothing, its writer the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CataloguedComment {
    pub id: CommentId,
    pub project: ProjectLink,
    pub about: About,
    pub visibility: Visibility,
    /// What it says; none once it was erased.
    pub text: Option<CommentText>,
    pub written_by: Agent,
    pub written_at: OffsetDateTime,
    /// When it was submitted; until then it is a draft, which only whoever wrote it sees.
    pub submitted_at: Option<OffsetDateTime>,
    /// Whether what it says was changed after it was submitted.
    pub edited: bool,
    /// Whether the authors marked it done.
    pub done: bool,
    /// Whether it lies in the project's trash. It is listed then only while replies wait on it,
    /// saying nothing, and it is counted nowhere.
    pub in_the_trash: bool,
}

impl CataloguedComment {
    pub fn is_draft(&self) -> bool {
        self.submitted_at.is_none()
    }

    /// Whether its words and its writer were taken away as its writer left.
    pub fn is_erased(&self) -> bool {
        self.text.is_none()
    }

    /// Whether it is left for the authors to work through: a comment given and not done yet.
    /// A comment for the readers is the authors' own, so it is never pending; one for its writer alone is pending for them.
    pub fn is_pending(&self) -> bool {
        !self.is_draft()
            && !self.done
            && !self.in_the_trash
            && self.visibility != Visibility::Readers
    }

    /// Whether the agent finds it: a draft or a comment for its writer alone only by whoever wrote it.
    pub fn is_found_by(&self, agent: &Agent) -> bool {
        (!self.is_draft() && self.visibility != Visibility::Private) || &self.written_by == agent
    }

    /// Whether it counts as given: submitted and not in the trash.
    pub fn is_given(&self) -> bool {
        !self.is_draft() && !self.in_the_trash
    }

    /// Whom what it says mentions; nobody once it was erased.
    pub fn mentioned(&self) -> Vec<Mentioned> {
        self.text
            .as_ref()
            .map(CommentText::mentioned)
            .unwrap_or_default()
    }
}

/// The comments as it now stands, kept for finding and counting it.
/// Each piece is kept by the listener of its events, a moment after it changed, apart from the transaction it changed in.
/// Pieces submitted at the same time are listed in the order they were written, and those written at the same time by their ids.
/// A reply is given on another piece, its subject: it is found by naming that piece among the subjects,
/// and never where no subjects are named, nor among whoever gave comments in a project.
/// A writer who is gone leaves a tombstone that says what they asked of what they submitted,
/// so a piece of theirs heard of only after their pieces were swept is settled as theirs were.
/// Personal data: `comments` keeps what someone wrote, and the account or guest who wrote it.
/// `givers` keeps who gave comments in each project.
/// `writer_tombstones` keeps only ids, what each writer asked, and times.
/// Kept so that comments are listed, found and counted.
/// Cleaned up: a piece's row is forgotten once the piece is deleted.
/// Its writer or an owner of its project may delete it.
/// `comments-sweep-deleted-reading-copy` deletes every piece of a deleted reading copy.
/// `drop-drafts-of-closed-reading-copies` deletes the drafts left in a closed copy.
/// `comments-drop-drafts-of-deleted-account` deletes a deleted account's drafts.
/// `comments-drop-drafts-of-guests-gone` deletes a guest's drafts once their shut-out settled or they were forgotten.
/// What a deleted account or a forgotten guest submitted stays, naming nobody,
/// unless they asked for their comments to go: then it is kept erased, saying nothing, its writer the system.
/// A piece erased gave nothing of anyone's, so it is among no givers.
/// `forget-old-comments-tombstones` forgets a writer's tombstone later.
#[async_trait]
pub trait CommentCatalog: Send + Sync {
    /// Keeps a piece as it now stands, in place of what was kept of it before.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        piece: &CataloguedComment,
    ) -> Result<(), CatalogError>;

    /// Forgets a deleted piece, answering what it was given on; none if it was not kept.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        piece: &CommentId,
    ) -> Result<Option<Subject>, CatalogError>;

    /// One piece, drafted or submitted, if it is kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote and needs no second connection.
    async fn piece(
        &self,
        within: Option<&mut Transaction>,
        piece: &CommentId,
    ) -> Result<Option<CataloguedComment>, CatalogError>;

    /// The pieces asked for that are kept, drafted or submitted, each once, in no order; one not kept is left out.
    async fn pieces(&self, pieces: &[CommentId]) -> Result<Vec<CataloguedComment>, CatalogError>;

    /// The ids of every piece kept, drafted or submitted, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError>;

    /// How many pieces are kept, drafted or submitted.
    async fn count(&self) -> Result<u64, CatalogError>;

    /// A writer's own drafts where asked, oldest first.
    async fn drafts_of(
        &self,
        asked: &Asked,
        writer: &Agent,
    ) -> Result<Vec<CataloguedComment>, CatalogError>;

    /// The comments submitted where asked, drafts left out, if asked only what is pending or done,
    /// in the order the page asks for, after the piece it names, and no more than it asks for.
    async fn submitted(
        &self,
        asked: &Asked,
        status: Option<Status>,
        page: &Page,
    ) -> Result<Vec<CataloguedComment>, CatalogError>;

    /// How many comments submitted where asked is pending, not done yet: on each scene and section, and in all.
    async fn pending(&self, asked: &Asked) -> Result<Pending, CatalogError>;

    /// The drafts on a subject, by anyone, in the order of their ids, after the one given if any, no more than asked,
    /// to be dropped as the subject closes. Going on after the last one found walks them all once,
    /// however soon the catalog shows them dropped.
    async fn drafts_on(
        &self,
        subject: &Subject,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError>;

    /// The pieces given or drafted on a subject, in the order of their ids, after the one given if any, no more than asked,
    /// to be swept as the subject goes. Going on after the last one found walks them all once,
    /// however soon the catalog shows them swept.
    async fn pieces_on(
        &self,
        subject: &Subject,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError>;

    /// What a writer submitted, comments and replies in every project, in the order of their ids,
    /// after the one given if any, no more than asked, to be erased as they leave asking for their comments to go.
    /// Going on after the last one found walks them all once, however soon the catalog shows them erased.
    async fn given_by(
        &self,
        writer: &Agent,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError>;

    /// Laid again, it keeps what was laid first.
    async fn lay_tombstone_of_writer(
        &self,
        transaction: &mut Transaction,
        writer: &Agent,
        with_their_comments: WithTheirComments,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Read from their tombstone; none for a writer who is not gone, or whose tombstone was forgotten already.
    /// A caller holding a transaction passes it, so the read sees what it wrote and needs no second connection.
    async fn what_gone_writer_asked_for_comments(
        &self,
        within: Option<&mut Transaction>,
        writer: &Agent,
    ) -> Result<Option<WithTheirComments>, CatalogError>;

    /// Forgets the writers' tombstones laid before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_writer_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Whoever submitted comments in a project, in the order they first submitted any, what was erased left out.
    async fn givers_in(&self, project: &ProjectLink) -> Result<Vec<Agent>, CatalogError>;

    /// The comments among those named that anyone but their writer replied to,
    /// counting only replies submitted, not erased and not seen by their writer alone, as `givers_on` does.
    async fn replied_to_by_others(
        &self,
        comments: &[CommentId],
    ) -> Result<HashSet<CommentId>, CatalogError>;

    /// Whoever submitted comments on a subject, or a reply in a thread there, each once, in no order, what was erased left out:
    /// on a reading copy its comments and their replies, on a comment the replies to it.
    async fn givers_on(&self, subject: &Subject) -> Result<Vec<Agent>, CatalogError>;

    /// How many comments each subject holds, in the order asked: what is submitted, done or not,
    /// what is pending, as comments not done yet, and the asker's own drafts.
    async fn counted_on(
        &self,
        subjects: &[Subject],
        asker: &Agent,
    ) -> Result<Vec<Counted>, CatalogError>;
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    fn open_until(until: Option<OffsetDateTime>) -> KnownReadingCopy {
        KnownReadingCopy {
            project: ProjectLink::from("project_loom"),
            open_until: until,
        }
    }

    #[test]
    fn a_copy_is_open_until_its_time_comes_and_one_without_end_always() {
        // given: a time a copy closes at
        let closes = OffsetDateTime::UNIX_EPOCH + Duration::days(30);

        // expect: it is open before then, and closed from then on
        assert!(open_until(Some(closes)).is_open_at(closes - Duration::seconds(1)));
        assert!(!open_until(Some(closes)).is_open_at(closes));
        // and: a copy open without end is open at any time
        assert!(open_until(None).is_open_at(closes + Duration::days(3650)));
    }
}
