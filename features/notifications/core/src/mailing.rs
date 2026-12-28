use std::sync::Arc;

use email::EmailAddress;
use limits::{Admission, RateLimit, RateLimiter};
use mailing::Mailer;
use speech::Language;
use time::OffsetDateTime;

use crate::notice::Notice;
use crate::notifications::{Names, NotificationsCore};

/// How many notices one address is mailed each hour at most.
/// Past it, a notice is told only by the bell, so a busy thread or someone mentioning again and again
/// fills nobody's inbox, nor uses up the instance's mail for notices.
pub const NOTICES_TO_AN_ADDRESS_ALLOWED: RateLimit = RateLimit::hourly(10);

/// What the notices mailed to each address are counted under.
const MAILING_NOTICES_TO_AN_ADDRESS: &str = "mailing-notices-to-an-address";

/// How notices are mailed: through which mailer, with links to the address the instance is served at,
/// each mail counted in the instance's rate limit on mail for notices, and in the rate limit on notices to its address.
#[derive(Clone)]
pub struct NoticeMailing {
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) links_to: String,
    pub(crate) mail_limiter: RateLimiter,
    pub(crate) to_an_address: RateLimiter,
}

impl NoticeMailing {
    /// Notices mailed through the mailer, their links leading to the address the instance is served at,
    /// as configured, each mail counted in the rate limit, and in one of its own for each address,
    /// kept in the same throttles.
    pub fn through(mailer: Arc<dyn Mailer>, public_url: &str, mail_limiter: RateLimiter) -> Self {
        Self {
            mailer,
            links_to: public_url.trim().trim_end_matches('/').to_owned(),
            to_an_address: mail_limiter
                .apart(MAILING_NOTICES_TO_AN_ADDRESS, NOTICES_TO_AN_ADDRESS_ALLOWED),
            mail_limiter,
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

    /// Sends a notice's mail to its recipient's address, and answers whether it went out.
    /// The mail ends with the link that stops every mail to the address.
    /// It does not go out where the instance mails nothing.
    /// It does not go out to whoever stopped mail from the instance.
    /// It does not go out when its address had its notices of the hour already,
    /// when the rate limit on mail for notices is used up, or when the mailer fails.
    /// Each of these is logged.
    pub(crate) async fn send_mail(
        &self,
        to: &EmailAddress,
        notice: &Notice,
        names: &Names,
        language: Language,
        at: OffsetDateTime,
    ) -> bool {
        let Some(mailing) = &self.mailing else {
            tracing::warn!("a notice was not mailed: the instance mails nothing");
            return false;
        };
        let unsubscribe_token = match self.unsubscribe_token_for(notice.recipient(), to).await {
            Ok(Some(unsubscribe_token)) => unsubscribe_token,
            Ok(None) => {
                tracing::info!("a notice was not mailed: its address unsubscribed");
                return false;
            }
            Err(failure) => {
                tracing::warn!(%failure, "a notice was not mailed: unsubscribing could not be asked");
                return false;
            }
        };
        let mail = crate::notice_mail::notice_mail(
            to,
            &mailing.links_to,
            notice.recipient(),
            notice.about(),
            names,
            &unsubscribe_token,
            language,
        );

        match mailing.to_an_address.admit_about(to.as_str(), at).await {
            Ok(Admission::Admitted) => {}
            Ok(Admission::Wait(_)) => {
                tracing::info!("a notice was not mailed: its address had its notices of the hour");
                return false;
            }
            Err(failure) => {
                tracing::warn!(%failure, "a notice was not mailed: the rate limit could not be asked");
                return false;
            }
        }
        match mailing.mail_limiter.admit(at).await {
            Ok(Admission::Admitted) => {}
            Ok(Admission::Wait(_)) => {
                tracing::warn!("a notice was not mailed: the mail for notices is used up");
                return false;
            }
            Err(failure) => {
                tracing::warn!(%failure, "a notice was not mailed: the rate limit could not be asked");
                return false;
            }
        }

        match mailing.mailer.send(mail).await {
            Ok(()) => true,
            Err(unsent) => {
                tracing::warn!(%unsent, "a notice was not mailed");
                false
            }
        }
    }
}
