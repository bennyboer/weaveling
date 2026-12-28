use std::sync::{Arc, LazyLock};

use blocks_support::{BlockedBy, BlockedFrom, BlockedSubject};
use email::{AddressDigest, EmailAddress};
use limits::{Admission, RateLimit, RateLimiter, TriesLimit};
use mailing::{Block, Foot, Letter, Link, Mail, Mailer};
use speech::{Catalogue, Language};

use crate::guests::GuestsCore;
use crate::secrets::AccessToken;

/// How many own links the instance mails guests at most, unless it is configured otherwise.
/// Whoever holds a link causes them, so they are limited apart from the mail of accounts.
pub const GUEST_LINKS_ALLOWED: RateLimit = RateLimit::hourly(100);

/// How often one address is mailed its own link on joining before each further one waits, doubling up to an hour,
/// as whoever holds a link may join with any address.
pub(crate) const JOINED_LINKS_MAILED: TriesLimit = TriesLimit::free(3);

/// What own links mailed on joining are counted under, for each address.
const MAILING_JOINED_LINKS: &str = "mailing-joined-links";

/// The words of the mails guests are sent, in every language.
static MAIL_WORDS: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::of(&[
        (Language::English, include_str!("../mail/en.ftl")),
        (Language::German, include_str!("../mail/de.ftl")),
        (Language::Spanish, include_str!("../mail/es.ftl")),
        (Language::French, include_str!("../mail/fr.ftl")),
        (Language::Portuguese, include_str!("../mail/pt-BR.ftl")),
    ])
});

/// How the guests feature mails guests: through which mailer, with links to the address the instance is served at,
/// each mail counted in a rate limit on guests' own links, if it keeps one.
#[derive(Clone)]
pub struct GuestMailing {
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) links_to: String,
    pub(crate) mail_limiter: Option<RateLimiter>,
}

impl GuestMailing {
    /// Guests mailed through the mailer, their links leading to the address the instance is served at, as configured,
    /// never to a host named in a request.
    pub fn through(mailer: Arc<dyn Mailer>, public_url: &str) -> Self {
        Self {
            mailer,
            links_to: public_url.trim().trim_end_matches('/').to_owned(),
            mail_limiter: None,
        }
    }

    /// Counts each mail to a guest in a rate limit on guests' own links.
    pub fn counted_in(self, mail_limiter: RateLimiter) -> Self {
        Self {
            mail_limiter: Some(mail_limiter),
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
    /// A rate limit used up does not count: a mail held back by it leaves the link to be passed on by hand.
    pub fn mails_guests(&self) -> bool {
        self.mailing.is_some()
    }

    /// Mails a guest their own link to what they joined, and answers whether it went out.
    /// Not mailing it refuses nothing: the guest was shown the link once already.
    /// So an instance that mails nothing, an address that blocks mail from the instance or was mailed too often,
    /// a rate limit reached, or a mailer failing leaves it unmailed, logged.
    pub(crate) async fn own_link_mailed(
        &self,
        to: &EmailAddress,
        access_token: &AccessToken,
        subject_name: &str,
        language: Language,
    ) -> bool {
        if self.mailing.is_none() || !self.may_mail_on_joining(to).await {
            return false;
        }
        match self.mailing_admitted().await {
            Some(mailing) => {
                mailing
                    .mail_own_link(to, access_token, subject_name, OwnLink::Joined, language)
                    .await
            }
            None => false,
        }
    }

    /// Whether the address a guest joined with may be mailed their own link: it does not block mail
    /// from the instance, and it was not mailed too often on joining; the mail is counted for it.
    async fn may_mail_on_joining(&self, to: &EmailAddress) -> bool {
        let blocking_mail = blocks_support::Block {
            by: BlockedBy::Address(AddressDigest::of(to, &self.address_key)),
            subject: BlockedSubject::Instance,
            from: BlockedFrom::Mailing,
        };
        match self.blocks.is_blocked(None, &blocking_mail).await {
            Ok(false) => {}
            Ok(true) => {
                tracing::info!(
                    "a guest was not mailed: their address blocks mail from the instance"
                );
                return false;
            }
            Err(failure) => {
                tracing::warn!(%failure, "a guest was not mailed: the blocks could not be asked");
                return false;
            }
        }
        match self
            .throttles
            .admit(
                MAILING_JOINED_LINKS,
                to.as_str(),
                self.tries.mailing_joined_links,
                self.clock.now(),
            )
            .await
        {
            Ok(Admission::Admitted) => true,
            Ok(Admission::Wait(_)) => {
                tracing::warn!("a guest was not mailed: their address was mailed too often");
                false
            }
            Err(failure) => {
                tracing::warn!(%failure, "a guest was not mailed: the throttle could not be asked");
                false
            }
        }
    }

    /// How guests are mailed, if a mail may go out now: the instance mails guests,
    /// and the rate limit on guests' own links is not used up; the mail is counted in it.
    pub(crate) async fn mailing_admitted(&self) -> Option<&GuestMailing> {
        let mailing = self.mailing.as_ref()?;
        if let Some(mail_limiter) = &mailing.mail_limiter {
            match mail_limiter.admit(self.clock.now()).await {
                Ok(Admission::Admitted) => {}
                Ok(Admission::Wait(_)) => {
                    tracing::warn!("a guest was not mailed: the hour's mail is used up");
                    return None;
                }
                Err(failure) => {
                    tracing::warn!(%failure, "a guest was not mailed: the rate limit could not be asked");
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
    pub(crate) async fn mail_own_link(
        &self,
        to: &EmailAddress,
        access_token: &AccessToken,
        subject_name: &str,
        why: OwnLink,
        language: Language,
    ) -> bool {
        match self
            .mailer
            .send(crate::mailing::own_link_mail(
                to,
                &self.links_to,
                access_token,
                subject_name,
                why,
                language,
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
    why: OwnLink,
    language: Language,
) -> Mail {
    let named = [("name", subject_name), ("host", mailing::host_of(origin))];
    let why = match why {
        OwnLink::Joined => "own-joined",
        OwnLink::SentAgain => "own-again",
    };
    let say = |message: &str| MAIL_WORDS.say(language, message, &named);
    let said = |message: &str| say(&format!("{why}-{message}"));
    let letter = Letter {
        heading: said("heading"),
        blocks: vec![
            Block::Text(said("told")),
            Block::Button {
                label: say("own-open"),
                link: Link::into_instance(origin, &format!("/guest#{}", access_token.as_str())),
            },
            Block::Note(say("own-keep")),
        ],
        foot: vec![Foot::Why(said("why"))],
    };

    letter.mail(&to.to_string(), said("subject"), Some(origin), language)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_link_of_a_guest_sent_again_leads_back_and_says_the_one_before_is_done() {
        // given: priya's own link, asked for again
        let to = EmailAddress::new("priya@example.org").expect("an address is fine");
        let own = AccessToken::given("own_link_of_priya");

        // when: it is mailed
        let mail = own_link_mail(
            &to,
            "https://weaveling.example",
            &own,
            "Chapters 1\u{2013}3",
            OwnLink::SentAgain,
            Language::English,
        );

        // then: it leads to her own link, says the one before is done, and why she got it
        assert_eq!(mail.subject, "Your own link on Weaveling, again");
        assert_eq!(
            mail.body,
            "Your own link to \u{201c}Chapters 1\u{2013}3\u{201d}, again\n\n\
             Here is your own link to \u{201c}Chapters 1\u{2013}3\u{201d} on the Weaveling instance at weaveling.example, \
             as you asked for it again. The one before lets nobody in any more.\n\n\
             Open \u{201c}Chapters 1\u{2013}3\u{201d}:\nhttps://weaveling.example/guest#own_link_of_priya\n\n\
             Keep it to yourself: whoever has it gets in as you.\n\n\
             --\nYou get this mail because you asked for your own link again."
        );
        // and: no way to stop every mail, as she asked for this one
        assert_eq!(mail.unsubscribe_link, None);
    }

    #[test]
    fn every_language_says_what_english_says_in_the_mails() {
        // expect: the mails' words are alike in every language
        assert_eq!(MAIL_WORDS.unalike(), Vec::<String>::new());
    }

    #[test]
    fn the_own_link_of_a_guest_goes_out_in_the_language_asked_for() {
        // when: priya's own link is mailed in German, as she joined
        let mail = own_link_mail(
            &EmailAddress::new("priya@example.org").expect("an address is fine"),
            "https://weaveling.example",
            &AccessToken::given("own_link_of_priya"),
            "Kapitel 1\u{2013}3",
            OwnLink::Joined,
            Language::German,
        );

        // then: it says all in German, with German quotes
        assert_eq!(mail.subject, "Dein eigener Link bei Weaveling");
        assert!(
            mail.body
                .starts_with("Komm zur\u{fc}ck zu \u{201e}Kapitel 1\u{2013}3\u{201c}\n\n")
        );
        assert!(mail.body.contains(
            "\u{201e}Kapitel 1\u{2013}3\u{201c} \u{f6}ffnen:\nhttps://weaveling.example/guest#own_link_of_priya"
        ));
    }
}
