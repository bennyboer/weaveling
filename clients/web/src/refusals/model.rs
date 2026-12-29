use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub id: String,
    pub listener: String,
    pub routing: String,
    pub attempts: i32,
    pub why: String,
    pub given_up_at: OffsetDateTime,
    pub acknowledged: bool,
    pub may_be_tried_again: bool,
    /// Whether the list the refusing listener keeps was rebuilt since, so the change is no longer needed.
    pub rebuilt_since: bool,
}

/// What the alarm needs to know of the refusals: whether there are any,
/// whether any is not acknowledged, and the newest of those, to tell a fresh one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefusalsSummary {
    pub any: bool,
    pub newest_not_acknowledged: Option<String>,
}

/// Which refusals the dialog shows: those of one listener or of all of them,
/// and only those not acknowledged or all of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefusalsFilter {
    pub listener: Option<String>,
    pub shown: Shown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shown {
    #[default]
    NotAcknowledged,
    All,
}

/// The refusals a filter matches, newest first and as many as were asked for,
/// with how many it matches in all and how many of those are too old to try again.
/// The listeners are those that refused what is shown, each with how many, the most first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefusalsFound {
    pub refusals: Vec<Refusal>,
    pub matching: usize,
    pub too_old: usize,
    /// How many of them are no longer needed, as their list was rebuilt since.
    pub settled: usize,
    pub listeners: Vec<RefusingListener>,
}

impl RefusalsFound {
    pub fn to_try_again(&self) -> usize {
        self.matching - self.too_old - self.settled
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusingListener {
    pub listener: String,
    pub refused: usize,
}
