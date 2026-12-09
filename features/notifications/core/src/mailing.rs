use std::sync::Arc;

use email::EmailAddress;
use mailing::Mailer;
use throttling::{Admission, HourlyCap};
use time::OffsetDateTime;

use crate::notice::About;
use crate::notifications::{Names, NotificationsCore};

/// How notices are mailed: through which mailer, with links to the address the instance is served at,
/// each mail counted in the instance's hourly cap on mail to anyone.
#[derive(Clone)]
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

    /// Sends a notice's mail to its account's address, and answers whether it went out.
    /// It does not go out where the instance mails nothing, the address is not known,
    /// the hour's cap on mail is used up, or the mailer fails; each is logged.
    /// A notice that has no mail of its own here yet answers nothing.
    pub(crate) async fn send_mail(
        &self,
        to: Option<&EmailAddress>,
        about: &About,
        names: &Names,
        at: OffsetDateTime,
    ) -> Option<bool> {
        if crate::notice_mail::is_not_mailed_here(about) {
            return None;
        }
        let Some(mailing) = &self.mailing else {
            tracing::warn!("a notice was not mailed: the instance mails nothing");
            return Some(false);
        };
        let Some(to) = to else {
            tracing::warn!("a notice was not mailed: its account's address is not known");
            return Some(false);
        };
        let mail = crate::notice_mail::notice_mail(to, &mailing.links_to, about, names)?;

        match mailing.mail_cap.admit(at).await {
            Ok(Admission::Admitted) => {}
            Ok(Admission::Wait(_)) => {
                tracing::warn!("a notice was not mailed: the hour's mail is used up");
                return Some(false);
            }
            Err(failure) => {
                tracing::warn!(%failure, "a notice was not mailed: the cap could not be asked");
                return Some(false);
            }
        }

        match mailing.mailer.send(mail).await {
            Ok(()) => Some(true),
            Err(unsent) => {
                tracing::warn!(%unsent, "a notice was not mailed");
                Some(false)
            }
        }
    }
}
