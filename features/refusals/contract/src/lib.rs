use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RefusalDTO {
    pub id: String,
    pub listener: String,
    pub routing: String,
    pub attempts: i32,
    pub why: String,
    pub occurred_at: String,
    pub given_up_at: String,
    pub acknowledged_at: Option<String>,
    pub may_be_tried_again: bool,
    /// Whether the list its listener keeps was rebuilt from the start since its message happened,
    /// so it is no longer needed and may be let go.
    pub rebuilt_since: bool,
}

/// The refusals a filter matches, the newest first and as many as were asked for,
/// with how many it matches in all, how many of those are no longer needed as their list was rebuilt since,
/// and how many of the rest are too old to try again.
/// The listeners are those that refused what is shown, whichever listener is asked for,
/// each with how many, the most first.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RefusalsFoundDTO {
    pub refusals: Vec<RefusalDTO>,
    pub matching: i64,
    pub too_old: i64,
    pub settled: i64,
    pub listeners: Vec<RefusingListenerDTO>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RefusingListenerDTO {
    pub listener: String,
    pub refused: i64,
}

/// Whether anything was refused, and the newest refusal not acknowledged, for the alarm.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RefusalsSummaryDTO {
    pub any: bool,
    pub newest_not_acknowledged: Option<String>,
}

/// Which refusals to try again or let go all at once: those of one listener or of all of them,
/// and the acknowledged too or not.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RefusalsFilterDTO {
    pub listener: Option<String>,
    pub acknowledged_too: bool,
}

pub mod refused {
    pub const TOO_LATE_TO_TRY_AGAIN: &str = "too-late-to-try-again";
    pub const LISTENER_INVALID: &str = "listener-invalid";
    pub const NOT_AN_OPERATOR: &str = "not-an-operator";

    pub const EVERY: [&str; 3] = [TOO_LATE_TO_TRY_AGAIN, LISTENER_INVALID, NOT_AN_OPERATOR];
}
