use std::sync::Arc;

use email::EmailAddress;
use mailing::{Mail, Mailer};
use throttling::{Admission, HourlyCap};

use crate::guests::GuestsCore;
use crate::secrets::AccessToken;

/// How the guests feature mails guests: through which mailer, with links to the address the instance is served at,
/// each mail counted in the instance's hourly cap on mail to anyone, if it keeps one.
#[derive(Clone)]
pub struct GuestMailing {
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) links_to: String,
    pub(crate) mail_cap: Option<HourlyCap>,
}

impl GuestMailing {
    /// Guests mailed through the mailer, their links leading to the address the instance is served at, as configured,
    /// never to a host named in a request.
    pub fn through(mailer: Arc<dyn Mailer>, public_url: &str) -> Self {
        Self {
            mailer,
            links_to: public_url.trim().trim_end_matches('/').to_owned(),
            mail_cap: None,
        }
    }

    /// Counts each mail to a guest in the instance's hourly cap on mail to anyone.
    pub fn counted_in(self, mail_cap: HourlyCap) -> Self {
        Self {
            mail_cap: Some(mail_cap),
            ..self
        }
    }
}

impl GuestsCore {
    /// Mails guests where they leave an address: their own link, for now.
    pub fn mailing_guests(self, mailing: GuestMailing) -> Self {
        Self {
            mailing: Some(mailing),
            ..self
        }
    }

    /// Mails a guest their own link to what they joined, and answers whether it went out.
    /// Not mailing it refuses nothing: the guest was shown the link once already.
    /// So an instance that mails nothing, an hour's cap reached, or a mailer failing leaves it unmailed, logged.
    pub(crate) async fn own_link_mailed(
        &self,
        to: &EmailAddress,
        access_token: &AccessToken,
        subject_name: &str,
    ) -> bool {
        let Some(mailing) = &self.mailing else {
            return false;
        };
        if let Some(mail_cap) = &mailing.mail_cap {
            match mail_cap.admit(self.clock.now()).await {
                Ok(Admission::Admitted) => {}
                Ok(Admission::Wait(_)) => {
                    tracing::warn!("a guest's own link was not mailed: the hour's mail is used up");
                    return false;
                }
                Err(failure) => {
                    tracing::warn!(%failure, "a guest's own link was not mailed: the cap could not be asked");
                    return false;
                }
            }
        }

        match mailing
            .mailer
            .send(own_link_mail(
                to,
                &mailing.links_to,
                access_token,
                subject_name,
            ))
            .await
        {
            Ok(()) => true,
            Err(unsent) => {
                tracing::warn!(%unsent, "a guest's own link was not mailed");
                false
            }
        }
    }
}

fn own_link_mail(
    to: &EmailAddress,
    origin: &str,
    access_token: &AccessToken,
    subject_name: &str,
) -> Mail {
    Mail {
        to: to.to_string(),
        subject: "Your own link on Weaveling".to_owned(),
        body: format!(
            "You joined \u{201c}{subject_name}\u{201d} on the Weaveling instance at {origin}. Follow your own link to come back to it, on any device: {origin}/guest/{}\n\nKeep it to yourself: whoever has it gets in as you.",
            access_token.as_str()
        ),
    }
}
