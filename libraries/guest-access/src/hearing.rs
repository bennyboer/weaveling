use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Agent;
use transacting::Transaction;

use crate::Subject;

/// What a feature's core hears of guests: who was let in to which subject from outside its project.
///
/// The listener laid out by the guests' contract calls it, so every feature hears it the same way.
#[async_trait]
pub trait HearsGuestAccess: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// A guest, with or without an account, was let in to a subject, as the guests reported it.
    async fn let_guest_in(
        &self,
        within: Option<&mut Transaction>,
        guest: &Agent,
        subject: &Subject,
    ) -> Result<(), Self::Refused>;
}
