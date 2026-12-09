use std::sync::Arc;

use mailing::Mailer;
use throttling::HourlyCap;
use transacting::Transaction;

use crate::error::NotificationsError;
use crate::id::NoticeId;
use crate::notifications::NotificationsCore;

/// How notices are mailed: through which mailer, with links to the address the instance is served at,
/// each mail counted in the instance's hourly cap on mail to anyone.
#[derive(Clone)]
#[expect(dead_code, reason = "mailed by the core from 5c2b2 on")]
pub struct NoticeMailing {
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) links_to: String,
    pub(crate) mail_cap: HourlyCap,
}

impl NoticeMailing {
    /// Notices mailed through the mailer, their links leading to the address the instance is served at,
    /// as configured, each mail counted in the cap.
    pub fn through(mailer: Arc<dyn Mailer>, public_url: &str, mail_cap: HourlyCap) -> Self {
        Self {
            mailer,
            links_to: public_url.trim().trim_end_matches('/').to_owned(),
            mail_cap,
        }
    }
}

impl NotificationsCore {
    /// Mails notices that come by mail.
    /// Without it, every such notice is recorded as not delivered by mail.
    pub fn mailing_notices(mut self, mailing: NoticeMailing) -> Self {
        self.mailing = Some(mailing);

        self
    }

    /// Mails a notice that awaits going out by mail, and records whether it went out.
    /// A notice that does not come by mail, or was tried by it already, is left as it is.
    pub async fn mail(
        &self,
        within: Option<&mut Transaction>,
        notice: &NoticeId,
    ) -> Result<(), NotificationsError> {
        // TODO 5c2b2: mail the notice to its account's address and record whether it went out
        let _ = (within, notice, &self.mailing);

        Ok(())
    }
}
