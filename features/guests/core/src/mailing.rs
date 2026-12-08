use std::sync::Arc;

use email::EmailAddress;
use eventsourcing::Agent;
use mailing::{Mail, Mailer};
use throttling::{Admission, HourlyCap};

use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::invitation_mail::{Link, Shared};
use crate::secrets::AccessToken;
use crate::subject::{KnownSubject, Subject};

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
        link: Link<'_>,
        shared: &Shared,
    ) -> bool {
        match self.mailing_admitted().await {
            Some(mailing) => mailing.invitation_sent(to, link, shared).await,
            None => false,
        }
    }

    /// What an invitation's mail tells of what is shared, as the agent mailing it invites:
    /// their name, the names of the work and of the subject, and until when it is open.
    pub(crate) async fn shared_as_mailed(
        &self,
        subject: &Subject,
        known: &KnownSubject,
        agent: &Agent,
    ) -> Result<Shared, GuestsError> {
        let by = match crate::guests::issued_by(agent) {
            Some(account) => self.names.name_of(&account).await?,
            None => None,
        };

        Ok(Shared {
            by,
            work_name: self.project_names.name_of(&known.project).await?,
            subject_name: self.subject_name(subject).await?,
            open_until: known.open_until,
        })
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
        link: Link<'_>,
        shared: &Shared,
    ) -> bool {
        match self
            .mailer
            .send(crate::invitation_mail::invitation_mail(
                to,
                &self.links_to,
                link,
                shared,
            ))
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
