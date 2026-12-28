use std::sync::{Arc, LazyLock};

use email::{AddressDigest, EmailAddress};
use limits::{Admission, RateLimiter, TriesLimit};
use mailing::{Block, Foot, Letter, Link, Mail, Mailer};
use speech::{Catalogue, Language};

use crate::address_link::AddressLinkToken;
use crate::blocks::BlocksCore;
use crate::error::BlocksError;

/// What the throttles count links asked for under, by the address's digest.
const ASKING_ADDRESS_LINKS: &str = "asking-address-links";

/// How often a link may be asked for one address before asking is held back.
/// The operator may set how many are free, as `[limits.tries] asking_for_address_links`.
pub const ADDRESS_LINKS_ASKED: TriesLimit = TriesLimit::free(3);

/// The words of the mail with the link to what an address blocks, in every language.
static MAIL_WORDS: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::of(&[
        (Language::English, include_str!("../mail/en.ftl")),
        (Language::German, include_str!("../mail/de.ftl")),
        (Language::Spanish, include_str!("../mail/es.ftl")),
        (Language::French, include_str!("../mail/fr.ftl")),
        (Language::Portuguese, include_str!("../mail/pt-BR.ftl")),
    ])
});

/// How the blocks feature mails a link to what an address blocks: through which mailer,
/// leading to the address the instance is served at, each mail counted in the instance's rate limit
/// on mail to anyone, if it keeps one.
#[derive(Clone)]
pub struct AddressLinkMailing {
    mailer: Arc<dyn Mailer>,
    links_to: String,
    mail_limiter: Option<RateLimiter>,
}

impl AddressLinkMailing {
    /// Links mailed through the mailer, leading to the address the instance is served at, as configured,
    /// never to a host named in a request.
    pub fn through(mailer: Arc<dyn Mailer>, public_url: &str) -> Self {
        Self {
            mailer,
            links_to: public_url.trim().trim_end_matches('/').to_owned(),
            mail_limiter: None,
        }
    }

    /// Counts each mail with a link in the instance's rate limit on mail to anyone.
    pub fn counted_in(self, mail_limiter: RateLimiter) -> Self {
        Self {
            mail_limiter: Some(mail_limiter),
            ..self
        }
    }
}

impl BlocksCore {
    /// Mails links to what an address blocks.
    pub fn mailing_address_links(mut self, mailing: AddressLinkMailing) -> Self {
        self.mailing = Some(mailing);

        self
    }

    /// Mails a link to what the address blocks, lasting a day, in the language asked for.
    /// It is mailed whatever the address blocks, nothing at all included, so asking tells nobody what it blocks.
    /// Asked too often for one address, it is held back a while; what is given as an address must be one.
    /// An instance that mails nothing, a rate limit reached or a mailer failing leaves it unmailed, logged,
    /// and answered alike.
    pub async fn ask_address_link(
        &self,
        email: &str,
        language: Language,
    ) -> Result<(), BlocksError> {
        let address = EmailAddress::new(email).map_err(|_| BlocksError::AddressUnreadable)?;
        self.assert_address_link_may_be_asked(&address).await?;
        let Some(mailing) = self.mailing_admitted().await else {
            return Ok(());
        };
        let mail = crate::mailing::address_link_mail(
            &address,
            &mailing.links_to,
            &self.address_link_token_for(&address),
            language,
        );
        if let Err(unsent) = mailing.mailer.send(mail).await {
            tracing::warn!(%unsent, "a link to what an address blocks was not mailed");
        }

        Ok(())
    }

    /// Counts a link asked for the address, by its digest alone, held back once it was asked too often.
    async fn assert_address_link_may_be_asked(
        &self,
        address: &EmailAddress,
    ) -> Result<(), BlocksError> {
        let digest = AddressDigest::of(address, &self.address_key);
        match self
            .throttles
            .admit(
                ASKING_ADDRESS_LINKS,
                digest.as_str(),
                self.asking_address_links,
                self.clock.now(),
            )
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(BlocksError::TriesHeldBack { wait }),
        }
    }

    /// How links are mailed, if a mail may go out now: the instance mails,
    /// and the rate limit on mail to anyone is not used up; the mail is counted in it.
    async fn mailing_admitted(&self) -> Option<&AddressLinkMailing> {
        let mailing = self.mailing.as_ref()?;
        if let Some(mail_limiter) = &mailing.mail_limiter {
            match mail_limiter.admit(self.clock.now()).await {
                Ok(Admission::Admitted) => {}
                Ok(Admission::Wait(_)) => {
                    tracing::warn!(
                        "a link to what an address blocks was not mailed: the hour's mail is used up"
                    );
                    return None;
                }
                Err(failure) => {
                    tracing::warn!(%failure, "a link to what an address blocks was not mailed: the rate limit could not be asked");
                    return None;
                }
            }
        }

        Some(mailing)
    }
}

/// The mail with a link to what an address blocks. It carries no way to stop every mail, as it was asked for.
fn address_link_mail(
    to: &EmailAddress,
    origin: &str,
    token: &AddressLinkToken,
    language: Language,
) -> Mail {
    let named = [("host", mailing::host_of(origin))];
    let say = |message: &str| MAIL_WORDS.say(language, message, &named);
    let letter = Letter {
        heading: say("address-link-heading"),
        blocks: vec![
            Block::Text(say("address-link-told")),
            Block::Button {
                label: say("address-link-open"),
                link: Link::into_instance(origin, &format!("/blocked/address#{}", token.as_str())),
            },
            Block::Note(say("address-link-lasts")),
        ],
        foot: vec![Foot::Why(say("address-link-why"))],
    };

    letter.mail(
        &to.to_string(),
        say("address-link-subject"),
        Some(origin),
        language,
    )
}

#[cfg(test)]
mod tests {
    use email::AddressKey;
    use time::OffsetDateTime;

    use super::*;

    fn lenas_link() -> Mail {
        crate::mailing::address_link_mail(
            &EmailAddress::new("lena@example.org").expect("an address is fine"),
            "https://weaveling.example",
            &AddressLinkToken::presented("the_token"),
            Language::English,
        )
    }

    #[test]
    fn the_mail_leads_to_what_the_address_blocks_for_a_day_and_says_why_it_came() {
        // when: a link is mailed to lena's address
        let mail = crate::mailing::tests::lenas_link();

        // then: it leads to the page with the token behind the `#`, says it lasts a day, and why it came
        assert_eq!(
            mail.subject,
            "What your address blocks on weaveling.example"
        );
        assert_eq!(
            mail.body,
            "What your address blocks\n\n\
             Someone asked what this address blocks on the Weaveling instance at weaveling.example. \
             This link opens it, and lets you allow each project again.\n\n\
             See what this address blocks:\nhttps://weaveling.example/blocked/address#the_token\n\n\
             The link works for one day. Once it has run out, ask for a new one on the same page.\n\n\
             --\nYou get this mail because this link was asked for with your address. \
             Didn\u{2019}t ask? Leave this mail be: nothing changes unless the link is followed."
        );
        // and: no way to stop every mail, as it was asked for
        assert_eq!(mail.unsubscribe_link, None);
    }

    #[test]
    fn the_mail_goes_out_in_the_language_asked_for() {
        // when: the link is mailed in German
        let mail = crate::mailing::address_link_mail(
            &EmailAddress::new("lena@example.org").expect("an address is fine"),
            "https://weaveling.example",
            &AddressLinkToken::for_address(
                &EmailAddress::new("lena@example.org").expect("an address is fine"),
                &AddressKey::drawn(),
                OffsetDateTime::UNIX_EPOCH,
            ),
            Language::German,
        );

        // then: it says all in German
        assert_eq!(
            mail.subject,
            "Was deine Adresse bei weaveling.example blockiert"
        );
    }

    #[test]
    fn every_language_says_what_english_says_in_the_mail() {
        // expect: the mail's words are alike in every language
        assert_eq!(MAIL_WORDS.unalike(), Vec::<String>::new());
    }
}
