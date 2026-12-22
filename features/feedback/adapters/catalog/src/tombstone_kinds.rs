/// The kind of tombstone laid for a guest forgotten.
pub(crate) const GUEST: &str = "guest";

/// The kind of tombstone laid for whom a project knows its guests as, forgotten.
/// Laid again, at the later time, when they are forgotten again.
pub(crate) const KNOWN_PROJECT_GUEST: &str = "known-project-guest";
