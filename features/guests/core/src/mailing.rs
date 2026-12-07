use std::sync::Arc;

use email::EmailAddress;
use mailing::{Mail, Mailer};
use throttling::{Admission, HourlyCap};

use crate::guests::GuestsCore;
use crate::secrets::{AccessToken, LinkToken};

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

    /// Whether guests are mailed here at all, so they may be invited by email.
    /// An hour's cap used up does not count: a mail held back by it leaves the link to be passed on by hand.
    pub fn mails_guests(&self) -> bool {
        self.mailing.is_some()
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
        match self.mailing_admitted().await {
            Some(mailing) => {
                mailing
                    .own_link_sent(to, access_token, subject_name, OwnLink::Joined)
                    .await
            }
            None => false,
        }
    }

    /// Mails an invitation's link to the address it is meant for, and answers whether it went out.
    /// Not mailing it refuses nothing: the link stands, and its owners may copy it and pass it on themselves.
    /// So an instance that mails nothing, an hour's cap reached, or a mailer failing leaves it unmailed, logged.
    pub(crate) async fn invitation_mailed(
        &self,
        to: &EmailAddress,
        token: &LinkToken,
        subject_name: &str,
    ) -> bool {
        match self.mailing_admitted().await {
            Some(mailing) => mailing.invitation_sent(to, token, subject_name).await,
            None => false,
        }
    }

    /// How guests are mailed, if a mail may go out now: the instance mails guests,
    /// and the hour's cap on mail to anyone is not used up; the mail is counted in it.
    pub(crate) async fn mailing_admitted(&self) -> Option<&GuestMailing> {
        let mailing = self.mailing.as_ref()?;
        if let Some(mail_cap) = &mailing.mail_cap {
            match mail_cap.admit(self.clock.now()).await {
                Ok(Admission::Admitted) => {}
                Ok(Admission::Wait(_)) => {
                    tracing::warn!("a guest was not mailed: the hour's mail is used up");
                    return None;
                }
                Err(failure) => {
                    tracing::warn!(%failure, "a guest was not mailed: the cap could not be asked");
                    return None;
                }
            }
        }

        Some(mailing)
    }
}

/// Why a guest's own link is mailed: they just joined, or asked for it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnLink {
    Joined,
    SentAgain,
}

impl GuestMailing {
    /// Sends a guest their own link, admitted already, and answers whether it went out; a failure is logged.
    pub(crate) async fn own_link_sent(
        &self,
        to: &EmailAddress,
        access_token: &AccessToken,
        subject_name: &str,
        why: OwnLink,
    ) -> bool {
        match self
            .mailer
            .send(own_link_mail(
                to,
                &self.links_to,
                access_token,
                subject_name,
                why,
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

impl GuestMailing {
    /// Sends an invitation's link to its address, admitted already, and answers whether it went out; a failure is logged.
    pub(crate) async fn invitation_sent(
        &self,
        to: &EmailAddress,
        token: &LinkToken,
        subject_name: &str,
    ) -> bool {
        match self
            .mailer
            .send(invitation_mail(to, &self.links_to, token, subject_name))
            .await
        {
            Ok(()) => true,
            Err(unsent) => {
                tracing::warn!(%unsent, "an invitation was not mailed");
                false
            }
        }
    }
}

// TODO G10d: who invited them, until when the copy is open, and whether a password is needed, worded as drafted.
fn invitation_mail(to: &EmailAddress, origin: &str, token: &LinkToken, subject_name: &str) -> Mail {
    let link = format!("{origin}/shared/{}", token.as_str());

    Mail {
        to: to.to_string(),
        subject: format!("You are invited to read \u{201c}{subject_name}\u{201d} on Weaveling"),
        body: format!(
            "You are invited to read \u{201c}{subject_name}\u{201d} on the Weaveling instance at {origin}, and to comment on it: {link}\n\nThis link is for you alone: only one person can join through it."
        ),
    }
}

fn own_link_mail(
    to: &EmailAddress,
    origin: &str,
    access_token: &AccessToken,
    subject_name: &str,
    why: OwnLink,
) -> Mail {
    let link = format!("{origin}/guest/{}", access_token.as_str());
    let (subject, told) = match why {
        OwnLink::Joined => (
            "Your own link on Weaveling",
            format!(
                "You joined \u{201c}{subject_name}\u{201d} on the Weaveling instance at {origin}. Follow your own link to come back to it, on any device: {link}"
            ),
        ),
        OwnLink::SentAgain => (
            "Your own link on Weaveling, again",
            format!(
                "Your own link to \u{201c}{subject_name}\u{201d} on the Weaveling instance at {origin}, as you asked for it again: {link}\n\nThe one before lets nobody in any more."
            ),
        ),
    };

    Mail {
        to: to.to_string(),
        subject: subject.to_owned(),
        body: format!("{told}\n\nKeep it to yourself: whoever has it gets in as you."),
    }
}
