/// The kind of tombstone laid for an invitation forgotten.
pub(crate) const GUEST_INVITATION: &str = "guest-invitation";

/// The kind of tombstone laid for a guest forgotten. Laid again when they are forgotten again.
pub(crate) const GUEST: &str = "guest";

/// The kind of tombstone laid for a guest a project knows, forgotten. Laid again when they are forgotten again.
pub(crate) const KNOWN_PROJECT_GUEST: &str = "known-project-guest";
