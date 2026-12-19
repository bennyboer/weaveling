use async_trait::async_trait;
use inbox::EffectHandler;
use messaging::{Failure, Message};
use notifications_contract::NOTED;
use notifications_core::{NoticeId, NotificationsCore};

/// Mails each notice that comes by mail, and records whether it went out.
/// The mail is sent with no transaction open, so a transaction tried again never sends it twice
/// and no write waits on the mail server; only the record of it is written in a transaction of its own.
pub struct MailNoticeListener {
    notifications: NotificationsCore,
}

impl MailNoticeListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl EffectHandler for MailNoticeListener {
    const NAME: &'static str = "mail-notice";
    const LISTENS_TO: &'static [&'static str] = &[NOTED];
    const WHEN_REFUSED: &'static str =
        "A notice that comes by mail was neither mailed nor recorded as not mailed.";

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        self.notifications
            .deliver_by_mail(None, &eventpublishing::aggregate_in::<NoticeId>(message)?)
            .await?;

        Ok(())
    }
}
