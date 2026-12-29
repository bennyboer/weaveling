mod hearing;
mod listening;
mod memory;
#[cfg(test)]
mod suite;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use hearing::HearsGuestAccess;
pub use memory::InMemoryGuestAccess;

/// The contract the listener of `guests-support` hears, for the code that listener lays out.
#[doc(hidden)]
pub use guests_contract as contract;

#[cfg(feature = "postgres")]
pub use postgres::PostgresGuestAccess;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteGuestAccess;

/// What the kind of the tombstone laid for a subject gone begins with, among a feature's own tombstones.
/// The subject's own kind follows, as in `guest-access:reading_copy`.
/// So it never meets a tombstone the feature lays for the subject itself.
pub const TOMBSTONE_KIND_PREFIX: &str = "guest-access:";

use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Agent;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

#[derive(Debug, Error)]
pub enum GuestAccessError {
    #[error(
        "only a guest, with or without an account, is let in to a subject from outside its project"
    )]
    NoGuest,
    #[error("who was let in where could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// Who was let in to which subject from outside its project, as far as a feature has heard:
/// guests without an account (`Agent::Guest`), and accounts that joined as themselves (`Agent::Account`).
///
/// A guest is let in and shut out again by the version of the guest that told it, so the newest word holds whatever
/// order the words come in. Once a subject is gone, everyone let in to it is forgotten, and its tombstone keeps
/// a late letting in from bringing anyone back, until no late word about it can arrive any more.
/// A guest forgotten on a subject leaves a tombstone of their own, telling when they were forgotten: a word told
/// before brings them back nowhere, while one told after does, as an account joins the same subject again
/// as the same guest.
/// Personal data: guest ids and account ids.
/// `guest_access` keeps who was let in to which subject.
/// `guest_access_forgotten` keeps when a guest was forgotten on a subject.
/// The tombstone of a subject gone is laid among the feature's own, of a kind like `guest-access:reading_copy`.
/// Kept so that a feature can check on its own who may see a subject.
/// Cleaned up: `forget_guest` forgets a guest when the guests forget them.
/// `subject_gone` forgets everyone let in to a subject that is gone.
/// Each feature's tombstones chore forgets the old tombstones of subjects gone,
/// and calls `forget_guest_tombstones_laid_before` for those of guests forgotten.
/// It is named like `forget-old-readings-tombstones`.
#[async_trait]
pub trait KnownGuestAccess: Send + Sync {
    /// Lets a guest in to a subject as of a version of the guest, told at a time, unless a newer word about them
    /// is kept; a subject gone lets nobody in, nor does a word told before the guest was forgotten there.
    async fn let_in(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError>;

    /// Lets a guest out of a subject as of a version of the guest, told at a time, unless a newer word about them
    /// is kept; they are kept shut out, so a late letting in does not bring them back.
    async fn shut_out(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        version: u64,
        told_at: OffsetDateTime,
    ) -> Result<(), GuestAccessError>;

    /// Forgets a guest on a subject, as they were forgotten at `at`, and lays their tombstone, so a word about them
    /// told before brings them back nowhere. Forgotten again later, the tombstone tells the later time.
    async fn forget_guest(
        &self,
        transaction: &mut Transaction,
        guest: &Agent,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError>;

    /// Forgets everyone let in to a subject, as it is gone, and lays its tombstone at `at`.
    async fn subject_gone(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestAccessError>;

    /// Forgets the tombstones of guests forgotten laid before `before`, the oldest first, at most `at_most`.
    /// Call it only once no late word about them can arrive any more. Returns how many were forgotten.
    /// The tombstones of subjects gone are forgotten with the feature's own.
    async fn forget_guest_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestAccessError>;

    /// Whether the agent was let in to the subject as a guest, and not shut out since.
    /// Read in the transaction given, if any, so it sees what that transaction wrote.
    async fn lets_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<bool, GuestAccessError>;

    /// The subjects the agent was let in to as a guest and not shut out of since, by their kind, then their id.
    async fn subjects_of(&self, guest: &Agent) -> Result<Vec<Subject>, GuestAccessError>;
}

/// A subject guests are let in to: its kind and its id, as the feature that holds it names them,
/// such as `reading_copy` and the copy's id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Subject {
    pub kind: String,
    pub id: String,
}

impl Subject {
    pub fn new(kind: &str, id: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            id: id.to_owned(),
        }
    }
}

/// The kind of the tombstone laid for a subject gone.
fn tombstone_kind(subject: &Subject) -> String {
    format!("{TOMBSTONE_KIND_PREFIX}{}", subject.kind)
}

/// A guest as the lists keep them: by their kind, `guest` or `account`, and their id.
/// Nobody else is let in as a guest.
fn kept_as(guest: &Agent) -> Option<(&'static str, String)> {
    match guest {
        Agent::Guest(id) => Some(("guest", id.to_string())),
        Agent::Account(id) => Some(("account", id.to_string())),
        Agent::Local | Agent::System => None,
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, GuestId};

    use super::*;

    #[test]
    fn guests_with_and_without_an_account_are_kept_by_their_kind_and_id_and_nobody_else() {
        // expect: a guest and an account kept apart by their kind, the instance and the system not at all
        assert_eq!(
            kept_as(&Agent::Guest(GuestId::from("guest_priya"))),
            Some(("guest", "guest_priya".to_owned()))
        );
        assert_eq!(
            kept_as(&Agent::Account(AccountId::from("account_marta"))),
            Some(("account", "account_marta".to_owned()))
        );
        assert_eq!(kept_as(&Agent::Local), None);
        assert_eq!(kept_as(&Agent::System), None);
    }
}
