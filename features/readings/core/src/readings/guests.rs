use eventsourcing::GuestId;
use transacting::Transaction;

use crate::error::ReadingsError;
use crate::id::ReadingCopyId;
use crate::readings::ReadingsCore;

impl ReadingsCore {
    /// Lets a guest read the reading copy they joined, as the guests tell it.
    pub async fn guest_joined(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        copy: &str,
    ) -> Result<(), ReadingsError> {
        let copy = copy
            .parse::<ReadingCopyId>()
            .map_err(|_| ReadingsError::ReadingCopyNotThere)?;

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_readers
                .let_read(transaction, guest, &copy)
                .await?;

            Ok(())
        })
    }
}
