use messaging::{ListenerName, Message};
use time::{Duration, OffsetDateTime};

use crate::id::RefusalId;

/// How long after its message happened a refusal may still be tried again.
/// It is the messaging's own, as the tombstones that late deliveries rely on are kept a day longer.
pub const RETRIABLE_FOR: Duration = messaging::RETRIABLE_FOR;

/// How long after its message happened a refusal nobody acknowledged is kept, with why it was refused.
/// After that it is deleted whole, as whatever its reason told may name someone.
pub const UNACKNOWLEDGED_KEPT_FOR: Duration = Duration::days(90);

/// A listener giving up on a message, as it is told: after how many attempts, why and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenUp {
    pub listener: ListenerName,
    pub message: Message,
    pub attempts: i32,
    pub why: String,
    pub at: OffsetDateTime,
}

/// A message a listener gave up on, as it is kept until it is tried again or forgotten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub id: RefusalId,
    pub listener: ListenerName,
    pub message: Message,
    pub attempts: i32,
    pub why: String,
    pub given_up_at: OffsetDateTime,
    pub acknowledged_at: Option<OffsetDateTime>,
}

impl Refusal {
    pub fn may_be_tried_again(&self, now: OffsetDateTime) -> bool {
        self.message.occurred_at >= crate::refusal::retriable_since(now)
    }

    /// Whether a rebuild of its listener's list that started at `rebuilt_from` makes it needless.
    /// The rebuild wrote every entry again from what happened up to then, so it holds what the message told
    /// if the message happened before the rebuild started.
    pub fn is_settled_by(&self, rebuilt_from: OffsetDateTime) -> bool {
        self.message.occurred_at < rebuilt_from
    }
}

/// The oldest a message may have happened and still be tried again.
pub fn retriable_since(now: OffsetDateTime) -> OffsetDateTime {
    now - RETRIABLE_FOR
}

/// Which refusals to look at: those of one listener or those of all of them.
/// Only those not acknowledged count, unless the acknowledged are asked for too.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefusalFilter {
    pub listener: Option<ListenerName>,
    pub acknowledged_too: bool,
}

impl RefusalFilter {
    pub fn matches(&self, refusal: &Refusal) -> bool {
        self.listener
            .as_ref()
            .is_none_or(|listener| &refusal.listener == listener)
            && self.shows(refusal)
    }

    /// Whether the refusal counts by whether it was acknowledged, whichever listener refused it.
    pub fn shows(&self, refusal: &Refusal) -> bool {
        self.acknowledged_too || refusal.acknowledged_at.is_none()
    }
}

/// The refusals a filter matches, the newest first and at most as many as asked for.
/// It says how many the filter matches in all, how many of those are settled by a rebuild of their list,
/// and how many of the rest are too old to try again.
/// The listeners are those that refused what the filter shows, whichever listener it names.
/// Each comes with how many it refused, the most first.
/// `rebuilt_from` tells, for the listeners of the refusals shown, when the last finished rebuild of their list started.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefusalsFound {
    pub refusals: Vec<Refusal>,
    pub matching: i64,
    pub too_old: i64,
    pub settled: i64,
    pub listeners: Vec<(ListenerName, i64)>,
    pub rebuilt_from: Vec<(ListenerName, OffsetDateTime)>,
}

impl RefusalsFound {
    /// Whether a refusal shown is settled by a rebuild of its listener's list.
    pub fn is_settled(&self, refusal: &Refusal) -> bool {
        self.rebuilt_from
            .iter()
            .any(|(listener, from)| listener == &refusal.listener && refusal.is_settled_by(*from))
    }
}

/// Whether there are any refusals, and the newest of those not acknowledged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefusalsSummary {
    pub any: bool,
    pub newest_not_acknowledged: Option<RefusalId>,
}
