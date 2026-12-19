mod access;
mod allowing;
mod asking;
mod cataloguing;
mod giving;
mod guests;
mod heard;
mod letting_in;
mod listing;
mod reading;
mod sweeping;
mod watching;

use std::sync::Arc;

use ::access::KeptAccess;
use account_names::AccountNameCatalog;
use authorizing::{AccessWatch, Act, Authorizer};
use clock::Clock;
use eventsourcing::{Agent, EventSourcingService, EventStore};
use guest_access::GuestAccessCatalog;
use transacting::Transactions;

use crate::about::{About, Subject};
use crate::catalog::{
    FeedbackCatalog, GuestNameCatalog, KnownProjectGuestCatalog, ReadingCopyCatalog, WatchCatalog,
};
use crate::error::FeedbackError;
use crate::following::FeedbackFollowers;
use crate::link::ReadingCopyLink;
use crate::piece::{Feedback, FeedbackEvent};
use crate::watches::{Watches, WatchesEvent};

pub(crate) use allowing::ReadAs;
pub use asking::{Asked, COUNTED_AT_ONCE, Counted, Order, Page, Pending, Places, Status};
pub use cataloguing::Catalogued;
pub use listing::{Giver, ListedFeedback, Mentionable, MentionedAs};

/// The reading copy a piece is given in; none for a reply, given on another piece.
pub(crate) fn reading_copy_of(about: &About) -> Option<ReadingCopyLink> {
    match about.subject() {
        Subject::ReadingCopy(copy) => Some(copy),
        Subject::Feedback(_) => None,
    }
}

/// The feedback feature's only way in.
#[derive(Clone)]
pub struct FeedbackCore {
    pub(crate) events: Arc<EventSourcingService<Feedback>>,
    pub(crate) feedback: Arc<dyn FeedbackCatalog>,
    pub(crate) copies: Arc<dyn ReadingCopyCatalog>,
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
        copies: Arc<dyn ReadingCopyCatalog>,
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
            events: Arc::new(EventSourcingService::new(events, clock.clone())),
            feedback,
            copies,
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
