use async_trait::async_trait;
use guests_contract::{FORGOTTEN, GuestEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{GuestLink, NotificationsCore};
use transacting::Transaction;

/// Forgets the notices kept for a guest without an account who asked to be forgotten,
/// with the messages they published, so nothing of the guest's address or link stays behind.
pub struct ForgetNoticesOfForgottenGuestListener {
    notifications: NotificationsCore,
}

impl ForgetNoticesOfForgottenGuestListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for ForgetNoticesOfForgottenGuestListener {
    const NAME: &'static str = "forget-notices-of-forgotten-guest";
    const LISTENS_TO: &'static [&'static str] = &[FORGOTTEN];
    const WHEN_REFUSED: &'static str = "A guest asked to be forgotten, but the notices kept for them were not deleted. They are deleted once they are old.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let GuestEventDTO::Forgotten { .. } = told.event.body else {
            return Err("this tells of no guest forgotten".into());
        };

        Ok(self
            .notifications
            .forget_guest(
                Some(transaction),
                &GuestLink::from(told.aggregate.id.as_str()),
            )
            .await?)
    }
}
