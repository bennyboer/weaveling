mod access;
mod allowing;
mod asked;
mod cataloguing;
mod counted;
pub(crate) mod giving;
mod guests;
mod heard;
mod letting_in;
pub(crate) mod limit;
mod listed_comment;
mod listing;
mod outlines;
mod page;
mod pending;
mod pending_drafts;
mod reading;
pub(crate) mod rebuilding;
mod remembered;
mod seeing;
mod status;
pub(crate) mod sweeping;
mod trashing;
mod watching;

use std::str::FromStr;
use std::sync::Arc;

use ::access::AccessAuthorizer;
use accounts_support::{AccountNames, KnownAccounts};
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::{Agent, EventSourcingService, EventStore};
use guests_support::KnownGuestAccess;
use limits::{RateLimit, RateLimiter, Throttles};
use outline_support::KnownOutlines;
use readings_support::{KnownReadingCopies, ReadingCopyOpenings};
use tombstones::Tombstones;
use transactions::Transactions;
use trash_keeping::Trash;

use crate::about::{About, Subject};
use crate::catalog::{
    CommentCatalog, DraftsDropped, KnownGuests, KnownProjectGuests, PendingDraftCatalog,
    WatchCatalog,
};
use crate::error::CommentsError;
use crate::following::CommentsFollowers;
use crate::id::CommentId;
use crate::link::ReadingCopyLink;
use crate::piece::CommentEvent;
use crate::service::CommentsService;
use crate::watches::{Watches, WatchesEvent};

pub(crate) use allowing::ReadAs;
pub use asked::{Asked, Places};
pub use cataloguing::Catalogued;
pub use counted::Counted;
pub use giving::{
    COMMENTING_ALLOWED, COMMENTS_ON_THE_LIVE_WORK, COMMENTS_PER_READING_COPY,
    DRAFTS_PER_READING_COPY, REPLIES_PER_COMMENT,
};
pub use limit::COUNTED_AT_ONCE;
pub use listed_comment::{ListedComment, MentionedAs};
pub use listing::{Giver, Mentionable};
pub use page::{Order, Page};
pub use pending::Pending;
pub use status::Status;

/// The reading copy a piece is given in; none for a reply, given on another piece.
pub(crate) fn reading_copy_of(about: &About) -> Option<ReadingCopyLink> {
    match about.subject() {
        Subject::ReadingCopy(copy) => Some(copy),
        Subject::Comment(_) | Subject::LiveWork(_) => None,
    }
}

/// The reading copy a draft is begun on. A piece about another piece is a reply,
/// which is sent at once and never drafted, so it is refused.
pub(crate) fn drafted_on(about: &About) -> Result<ReadingCopyLink, CommentsError> {
    crate::comments::reading_copy_of(about).ok_or(CommentsError::RepliesSentAtOnce)
}

/// What comments keep of its own: its events, its list, the drafts pending, the copies whose drafts were dropped,
/// the watches and their list, the followers it tells of changes, the tombstones it lays,
/// and the transactions they are written in.
pub struct CommentsStores {
    pub events: Arc<dyn EventStore<CommentEvent>>,
    pub comments: Arc<dyn CommentCatalog>,
    pub pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub drafts_dropped: Arc<dyn DraftsDropped>,
    pub watches: Arc<dyn EventStore<WatchesEvent>>,
    pub watchers: Arc<dyn WatchCatalog>,
    pub followers: Arc<dyn CommentsFollowers>,
    pub tombstones: Arc<dyn Tombstones>,
    /// The trash the comments members delete wait in, to be restored for a while.
    pub trash: Arc<dyn Trash>,
    pub transactions: Arc<dyn Transactions>,
    /// Counts the comments each account or guest gives, so they wait once they gave too much.
    pub throttles: Arc<dyn Throttles>,
}

/// What comments keep from other features' messages: the reading copies, the names of accounts and guests,
/// the guests a project knows, the guests let in, the works' outlines, and access.
pub struct Remembered {
    pub reading_copies: ReadingCopyParts,
    pub accounts: AccountParts,
    pub guests: Arc<dyn KnownGuests>,
    pub outlines: Arc<dyn KnownOutlines>,
    pub project_guests: Arc<dyn KnownProjectGuests>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub access: AccessAuthorizer,
}

/// What comments keep of the accounts: how it is written, and the names it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub names: Arc<dyn AccountNames>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part comments reads.
    pub fn of<T: KnownAccounts + AccountNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What comments keep of the reading copies: how it is written, and the openings it reads.
#[derive(Clone)]
pub struct ReadingCopyParts {
    pub kept: Arc<dyn KnownReadingCopies>,
    pub openings: Arc<dyn ReadingCopyOpenings>,
}

impl ReadingCopyParts {
    /// One store of what is kept of the reading copies, handed over as each part comments reads.
    pub fn of<T: KnownReadingCopies + ReadingCopyOpenings + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            openings: store,
        }
    }
}

/// The comments feature's only way in.
#[derive(Clone)]
pub struct CommentsCore {
    pub(crate) service: CommentsService,
    pub(crate) comments: Arc<dyn CommentCatalog>,
    pub(crate) reading_copies: ReadingCopyParts,
    pub(crate) pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub(crate) drafts_dropped: Arc<dyn DraftsDropped>,
    pub(crate) accounts: AccountParts,
    pub(crate) guests: Arc<dyn KnownGuests>,
    pub(crate) outlines: Arc<dyn KnownOutlines>,
    pub(crate) project_guests: Arc<dyn KnownProjectGuests>,
    pub(crate) guest_access: Arc<dyn KnownGuestAccess>,
    pub(crate) followers: Arc<dyn CommentsFollowers>,
    pub(crate) watches: Arc<EventSourcingService<Watches>>,
    pub(crate) watch_store: Arc<dyn EventStore<WatchesEvent>>,
    pub(crate) watchers: Arc<dyn WatchCatalog>,
    pub(crate) tombstones: Arc<dyn Tombstones>,
    pub(crate) trash: Arc<dyn Trash>,
    pub(crate) transactions: Arc<dyn Transactions>,
    pub(crate) access: AccessAuthorizer,
    pub(crate) authorizer: Arc<dyn Authorizer>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) giving: RateLimiter,
}

impl CommentsCore {
    pub fn new(
        stores: CommentsStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let CommentsStores {
            events,
            comments,
            pending_drafts,
            drafts_dropped,
            watches,
            watchers,
            followers,
            tombstones,
            trash,
            transactions,
            throttles,
        } = stores;
        let Remembered {
            reading_copies,
            accounts,
            guests,
            outlines,
            project_guests,
            guest_access,
            access,
        } = remembered;

        Self {
            service: CommentsService::new(events, clock.clone()),
            comments,
            reading_copies,
            pending_drafts,
            drafts_dropped,
            accounts,
            guests,
            outlines,
            project_guests,
            guest_access,
            followers,
            watches: Arc::new(EventSourcingService::new(watches.clone(), clock.clone())),
            watch_store: watches,
            watchers,
            tombstones,
            trash,
            transactions,
            access,
            authorizer,
            clock,
            giving: RateLimiter::new(giving::GIVING, COMMENTING_ALLOWED, throttles),
        }
    }

    /// Limits how many comments one account or guest may give in each stretch of time.
    pub fn limiting_giving(self, allowed: RateLimit) -> Self {
        Self {
            giving: self.giving.allowing(allowed),
            ..self
        }
    }

    /// Whether the agent may follow a project's comments live: whoever may read the project may.
    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, CommentsError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    /// Whether a follower of the project's comments may hear that a comment changed: not of someone else's comment
    /// for themselves alone, nor of one that is not kept. It reads the one comment from the catalog and nothing else,
    /// as it is asked for every change and every follower.
    pub async fn may_hear_of(&self, comment: &str, agent: &Agent) -> Result<bool, CommentsError> {
        let Ok(id) = CommentId::from_str(comment) else {
            return Ok(false);
        };

        Ok(self
            .comments
            .piece(None, &id)
            .await?
            .is_some_and(|piece| piece.is_found_by(agent)))
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }
}
