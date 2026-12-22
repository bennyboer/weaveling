use async_trait::async_trait;
use inbox::EffectHandler;
use messaging::{Failure, Message};
use notifications_contract::NOTED;
use notifications_core::{NoticeId, NotificationsCore};

/// Mails each notice that comes by mail, and records whether it went out.
/// The mail is claimed in a transaction of its own first, so a second instance or a redelivery
/// sends nothing. It is sent with no transaction open, so no write waits on the mail server;
/// only the record of it is written in a transaction of its own.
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

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        self.notifications
            .deliver_by_mail(&eventpublishing::aggregate_in::<NoticeId>(message)?)
            .await?;

        Ok(())
    }
}
