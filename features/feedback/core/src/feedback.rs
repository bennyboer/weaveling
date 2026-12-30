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
mod listed_feedback;
mod listing;
mod page;
mod pending;
mod pending_drafts;
mod reading;
pub(crate) mod rebuilding;
mod remembered;
mod status;
pub(crate) mod sweeping;
mod watching;

use std::sync::Arc;

use ::access::AccessAuthorizer;
use accounts_support::{AccountNames, KnownAccounts};
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::{Agent, EventSourcingService, EventStore};
use guests_support::KnownGuestAccess;
use limits::{RateLimit, RateLimiter, Throttles};
use readings_support::{KnownReadingCopies, ReadingCopyOpenings};
use tombstones::Tombstones;
use transactions::Transactions;

use crate::about::{About, Subject};
use crate::catalog::{
    DraftsDropped, FeedbackCatalog, KnownGuests, KnownProjectGuests, PendingDraftCatalog,
    WatchCatalog,
};
use crate::error::FeedbackError;
use crate::following::FeedbackFollowers;
use crate::link::ReadingCopyLink;
use crate::piece::FeedbackEvent;
use crate::service::FeedbackService;
use crate::watches::{Watches, WatchesEvent};

pub(crate) use allowing::ReadAs;
pub use asked::{Asked, Places};
pub use cataloguing::Catalogued;
pub use counted::Counted;
pub use giving::{
    COMMENTS_PER_READING_COPY, DRAFTS_PER_READING_COPY, GIVING_FEEDBACK_ALLOWED,
    REPLIES_PER_COMMENT,
};
pub use limit::COUNTED_AT_ONCE;
pub use listed_feedback::{ListedFeedback, MentionedAs};
pub use listing::{Giver, Mentionable};
pub use page::{Order, Page};
pub use pending::Pending;
pub use status::Status;

/// The reading copy a piece is given in; none for a reply, given on another piece.
pub(crate) fn reading_copy_of(about: &About) -> Option<ReadingCopyLink> {
    match about.subject() {
        Subject::ReadingCopy(copy) => Some(copy),
        Subject::Feedback(_) => None,
    }
}

/// The reading copy a draft is begun on. A piece about another piece is a reply,
/// which is sent at once and never drafted, so it is refused.
pub(crate) fn drafted_on(about: &About) -> Result<ReadingCopyLink, FeedbackError> {
    crate::feedback::reading_copy_of(about).ok_or(FeedbackError::RepliesSentAtOnce)
}

/// What feedback keeps of its own: its events, its list, the drafts pending, the copies whose drafts were dropped,
/// the watches and their list, the followers it tells of changes, the tombstones it lays,
/// and the transactions they are written in.
pub struct FeedbackStores {
    pub events: Arc<dyn EventStore<FeedbackEvent>>,
    pub feedback: Arc<dyn FeedbackCatalog>,
    pub pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub drafts_dropped: Arc<dyn DraftsDropped>,
    pub watches: Arc<dyn EventStore<WatchesEvent>>,
    pub watchers: Arc<dyn WatchCatalog>,
    pub followers: Arc<dyn FeedbackFollowers>,
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
    /// Counts the feedback each account or guest gives, so they wait once they gave too much.
    pub throttles: Arc<dyn Throttles>,
}

/// What feedback keeps from other features' messages: the reading copies, the names of accounts and guests,
/// the guests a project knows, the guests let in, and access.
pub struct Remembered {
    pub reading_copies: ReadingCopyParts,
    pub accounts: AccountParts,
    pub guests: Arc<dyn KnownGuests>,
    pub project_guests: Arc<dyn KnownProjectGuests>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub access: AccessAuthorizer,
}

/// What feedback keeps of the accounts: how it is written, and the names it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub names: Arc<dyn AccountNames>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part feedback reads.
    pub fn of<T: KnownAccounts + AccountNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What feedback keeps of the reading copies: how it is written, and the openings it reads.
#[derive(Clone)]
pub struct ReadingCopyParts {
    pub kept: Arc<dyn KnownReadingCopies>,
    pub openings: Arc<dyn ReadingCopyOpenings>,
}

impl ReadingCopyParts {
    /// One store of what is kept of the reading copies, handed over as each part feedback reads.
    pub fn of<T: KnownReadingCopies + ReadingCopyOpenings + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            openings: store,
        }
    }
}

/// The feedback feature's only way in.
#[derive(Clone)]
pub struct FeedbackCore {
    pub(crate) service: FeedbackService,
    pub(crate) feedback: Arc<dyn FeedbackCatalog>,
    pub(crate) reading_copies: ReadingCopyParts,
    pub(crate) pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub(crate) drafts_dropped: Arc<dyn DraftsDropped>,
    pub(crate) accounts: AccountParts,
    pub(crate) guests: Arc<dyn KnownGuests>,
    pub(crate) project_guests: Arc<dyn KnownProjectGuests>,
    pub(crate) guest_access: Arc<dyn KnownGuestAccess>,
    pub(crate) followers: Arc<dyn FeedbackFollowers>,
    pub(crate) watches: Arc<EventSourcingService<Watches>>,
    pub(crate) watch_store: Arc<dyn EventStore<WatchesEvent>>,
    pub(crate) watchers: Arc<dyn WatchCatalog>,
    pub(crate) tombstones: Arc<dyn Tombstones>,
    pub(crate) transactions: Arc<dyn Transactions>,
    pub(crate) access: AccessAuthorizer,
    pub(crate) authorizer: Arc<dyn Authorizer>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) giving: RateLimiter,
}

impl FeedbackCore {
    pub fn new(
        stores: FeedbackStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let FeedbackStores {
            events,
            feedback,
            pending_drafts,
            drafts_dropped,
            watches,
            watchers,
            followers,
            tombstones,
            transactions,
            throttles,
        } = stores;
        let Remembered {
            reading_copies,
            accounts,
            guests,
            project_guests,
            guest_access,
            access,
        } = remembered;

        Self {
            service: FeedbackService::new(events, clock.clone()),
            feedback,
            reading_copies,
            pending_drafts,
            drafts_dropped,
            accounts,
            guests,
            project_guests,
            guest_access,
            followers,
            watches: Arc::new(EventSourcingService::new(watches.clone(), clock.clone())),
            watch_store: watches,
            watchers,
            tombstones,
            transactions,
            access,
            authorizer,
            clock,
            giving: RateLimiter::new(giving::GIVING, GIVING_FEEDBACK_ALLOWED, throttles),
        }
    }

    /// Limits how many pieces of feedback one account or guest may give in each stretch of time.
    pub fn limiting_giving(self, allowed: RateLimit) -> Self {
        Self {
            giving: self.giving.allowing(allowed),
            ..self
        }
    }

    /// Whether the agent may follow a project's feedback live: whoever may read the project may.
    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, FeedbackError> {
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }
}
