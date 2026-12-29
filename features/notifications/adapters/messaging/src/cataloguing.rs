use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_contract::{DELIVERED, DISMISSED, NOT_DELIVERED, NOTED};
use notifications_core::{NoticeId, NotificationsCore};
use transactions::Transaction;

pub struct CatalogueNoticeListener {
    notifications: NotificationsCore,
}

impl CatalogueNoticeListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for CatalogueNoticeListener {
    const NAME: &'static str = "catalogue-notice";
    const LISTENS_TO: &'static [&'static str] = &[NOTED, DISMISSED, DELIVERED, NOT_DELIVERED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        Ok(self
            .notifications
            .catalogue(
                Some(transaction),
                &eventpublishing::aggregate_in::<NoticeId>(message)?,
            )
            .await?)
    }
}
