use eventsourcing::AggregateId;

use crate::error::GuestsError;
use crate::guest::GuestCommand;
use crate::guest_name::GuestName;
use crate::guests::GuestsCore;
use crate::id::GuestId;

impl GuestsCore {
    /// A guest goes by another name from now on, renamed as themselves;
    /// a name that is none is refused as on joining.
    pub async fn rename_guest(&self, guest: &GuestId, name: &str) -> Result<(), GuestsError> {
        let name = GuestName::new(name)?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.guest_events
                .execute(
                    transaction,
                    &AggregateId::from(guest),
                    GuestCommand::Rename(name.clone()),
                    &guest.acting(),
                )
                .await?;

            Ok::<_, GuestsError>(())
        })?;

        Ok(())
    }
}
