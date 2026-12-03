use eventsourcing::GuestId;
use transacting::Transaction;

use crate::assets::AssetsCore;
use crate::error::AssetsError;
use crate::uses::ReadingCopyLink;

impl AssetsCore {
    /// Keeps that a guest joined a reading copy, as the guests tell it.
    pub async fn guest_joined(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
        copy: &ReadingCopyLink,
    ) -> Result<(), AssetsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.guest_readers.joined(transaction, guest, copy).await?;

            Ok::<_, AssetsError>(())
        })
    }
}
