//! The keys under which an event names what it is about, beyond its own aggregate.

/// The project an event is about.
pub const PROJECT: &str = "project";

/// What a guest was let in to, written as its subject.
pub const SUBJECT: &str = "subject";

/// The account a guest is known as, when there is one.
pub const ACCOUNT: &str = "account";
