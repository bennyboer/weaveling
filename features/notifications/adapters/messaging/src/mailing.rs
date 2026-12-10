use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_contract::NOTED;
use notifications_core::{NoticeId, NotificationsCore};
use transacting::Transaction;

pub struct MailNoticeListener {
    notifications: NotificationsCore,
}

impl MailNoticeListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for MailNoticeListener {
    const NAME: &'static str = "mail-notice";
    const LISTENS_TO: &'static [&'static str] = &[NOTED];
    const WHEN_REFUSED: &'static str =
        "A notice that comes by mail was neither mailed nor recorded as not mailed.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        self.notifications
            .deliver_by_mail(
                Some(transaction),
                &eventpublishing::aggregate_in::<NoticeId>(message)?,
            )
            .await?;

        Ok(())
    }
}
