use guests_core::Subject;

/// The kind of tombstone laid for an invitation forgotten.
pub(crate) const GUEST_INVITATION: &str = "guest-invitation";

/// The kind of tombstone laid for a guest forgotten. Laid again when they are forgotten again.
pub(crate) const GUEST: &str = "guest";

/// The kind of tombstone laid for a guest a project knows, forgotten. Laid again when they are forgotten again.
pub(crate) const KNOWN_PROJECT_GUEST: &str = "known-project-guest";

/// The kind of tombstone laid for a reading copy gone.
pub(crate) const READING_COPY: &str = "reading-copy";

/// A subject's tombstone as its kind and its id, named for the kind of subject that is gone.
pub(crate) fn of_subject(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::ReadingCopy(copy) => (READING_COPY, copy.as_str()),
    }
}
