mod access;
mod allowing;
mod asked;
mod cataloguing;
mod counted;
mod giving;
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
mod remembered;
mod status;
mod sweeping;
mod watching;

use std::sync::Arc;

use ::access::KeptAccess;
use accounts_support::AccountNameCatalog;
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::{Agent, EventSourcingService, EventStore};
use guests_support::GuestAccessCatalog;
use transacting::Transactions;

use crate::about::{About, Subject};
use crate::catalog::{
    FeedbackCatalog, GuestNameCatalog, KnownProjectGuestCatalog, PendingDraftCatalog,
    ReadingCopyCatalog, WatchCatalog,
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

/// The feedback feature's only way in.
#[derive(Clone)]
pub struct FeedbackCore {
    pub(crate) service: FeedbackService,
    pub(crate) feedback: Arc<dyn FeedbackCatalog>,
    pub(crate) reading_copies: Arc<dyn ReadingCopyCatalog>,
    pub(crate) pending_drafts: Arc<dyn PendingDraftCatalog>,
    pub(crate) names: Arc<dyn AccountNameCatalog>,
    pub(crate) guest_names: Arc<dyn GuestNameCatalog>,
    pub(crate) known_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub(crate) guest_access: Arc<dyn GuestAccessCatalog>,
    pub(crate) followers: Arc<dyn FeedbackFollowers>,
    pub(crate) watches: Arc<EventSourcingService<Watches>>,
    pub(crate) watch_store: Arc<dyn EventStore<WatchesEvent>>,
    pub(crate) watchers: Arc<dyn WatchCatalog>,
    pub(crate) transactions: Arc<dyn Transactions>,
    pub(crate) access: KeptAccess,
    pub(crate) authorizer: Arc<dyn Authorizer>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl FeedbackCore {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        events: Arc<dyn EventStore<FeedbackEvent>>,
        feedback: Arc<dyn FeedbackCatalog>,
        reading_copies: Arc<dyn ReadingCopyCatalog>,
        pending_drafts: Arc<dyn PendingDraftCatalog>,
        names: Arc<dyn AccountNameCatalog>,
        guest_names: Arc<dyn GuestNameCatalog>,
        known_guests: Arc<dyn KnownProjectGuestCatalog>,
        guest_access: Arc<dyn GuestAccessCatalog>,
        followers: Arc<dyn FeedbackFollowers>,
        watches: Arc<dyn EventStore<WatchesEvent>>,
        watchers: Arc<dyn WatchCatalog>,
        transactions: Arc<dyn Transactions>,
        access: KeptAccess,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            service: FeedbackService::new(events, clock.clone()),
            feedback,
            reading_copies,
            pending_drafts,
            names,
            guest_names,
            known_guests,
            guest_access,
            followers,
            watches: Arc::new(EventSourcingService::new(watches.clone(), clock.clone())),
            watch_store: watches,
            watchers,
            transactions,
            access,
            authorizer,
            clock,
        }
    }

    /// Whether the agent may follow a project's feedback live: whoever may read the project may.
    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, FeedbackError> {
        Ok(self.authorizer.may(agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }
}
