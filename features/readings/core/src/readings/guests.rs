use eventsourcing::{AggregateId, GuestId, ServiceError};
use transacting::Transaction;

use crate::error::ReadingsError;
use crate::id::ReadingCopyId;
use crate::readings::ReadingsCore;

impl ReadingsCore {
    /// Lets a guest read the reading copy they joined, as the guests tell it.
    /// A guest heard of only once the copy is deleted, or of a copy never made, is let read nothing,
    /// so nothing is kept that its deletion would no longer forget.
    pub async fn guest_joined(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        copy: &str,
    ) -> Result<(), ReadingsError> {
        let copy = copy
            .parse::<ReadingCopyId>()
            .map_err(|_| ReadingsError::ReadingCopyNotThere)?;
        match self.events.latest(&AggregateId::from(&copy)).await {
            Ok(standing) if !standing.state.is_deleted() => {}
            Ok(_) | Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failed) => return Err(failed.into()),
        }

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_readers
                .let_read(transaction, guest, &copy)
                .await?;

            Ok(())
        })
    }
}
