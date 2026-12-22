//! The keys under which an event names what it is about, beyond its own aggregate.

/// The project an event is about.
pub const PROJECT: &str = "project";

/// What a guest was let in to, written as its subject.
pub const SUBJECT: &str = "subject";

/// The account a guest is known as, when there is one.
pub const ACCOUNT: &str = "account";

/// Since when a project knows someone as its guest, written as text.
/// Someone forgotten whole and joining again is known anew, their versions counted from the start,
/// so this tells what is told of them now from what was told before they were forgotten.
pub const KNOWN_SINCE: &str = "known-since";
