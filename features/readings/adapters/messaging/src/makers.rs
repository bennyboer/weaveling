use accounts_contract::{AccountEventDTO, DELETED};
use eventsourcing::AccountId;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use readings_core::ReadingsCore;
use transactions::Transaction;

/// Forgets, once an account is deleted, that it made the reading copies it made; the copies stay with their projects.
pub struct ForgetMakersOfDeletedAccountsListener {
    readings: ReadingsCore,
}

impl ForgetMakersOfDeletedAccountsListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for ForgetMakersOfDeletedAccountsListener {
    const NAME: &'static str = "readings-forget-makers-of-deleted-accounts";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let AccountEventDTO::Deleted { .. } = told.event.body else {
            return Err("this tells no account deleted".into());
        };

        Ok(self
            .readings
            .forget_maker(Some(transaction), &AccountId::from(told.aggregate.id))
            .await?)
    }
}
