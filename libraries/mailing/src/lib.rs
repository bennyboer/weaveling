mod dropping;
mod letter;
#[cfg(served)]
mod servers;

use std::fmt;
use std::sync::Mutex;

use async_trait::async_trait;
use serde::Serialize;
use thiserror::Error;

pub use dropping::DroppingMailer;
pub use letter::{Block, Foot, Letter, Link, Passage, Said, host_of};
#[cfg(served)]
pub use servers::{ResendKey, ResendMailer, Security, SmtpLogin, SmtpMailer, SmtpServer};

/// The Weaveling logo every mail shows above its card, as a PNG.
/// A mailer attaches it inline, named by `LOGO_CONTENT_ID`, as many mail programs show neither SVG nor `data:` images.
pub const LOGO: &[u8] = include_bytes!("logo.png");

/// The content id the HTML of a mail names the logo by, as `cid:weaveling-logo`.
pub const LOGO_CONTENT_ID: &str = "weaveling-logo";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    /// The plain text part.
    pub body: String,
    /// The HTML part, saying the same as the plain text.
    /// It shows the logo by `LOGO_CONTENT_ID`.
    pub html: String,
    /// Where a mail program unsubscribes the recipient with one click, if it may.
    /// It goes out as the `List-Unsubscribe` header.
    /// Beside it goes `List-Unsubscribe-Post: List-Unsubscribe=One-Click`, as RFC 8058 asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe_link: Option<String>,
    /// The name of whoever caused the mail, if anyone did.
    /// It shows as `Ada Lovelace via Weaveling`, still from the instance's own address, so the mail tells who it is from without being sent as them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caused_by: Option<String>,
}

/// How long a mail is waited on at most, before it is taken as not sent,
/// so a mail server that does not answer holds nothing up for long.
pub const SENDING_TAKES_AT_MOST: std::time::Duration = std::time::Duration::from_secs(20);

/// A mail that could not be sent, and why.
/// What is logged of it never names the address it was for.
#[derive(Error)]
#[error("a mail could not be sent: {because}")]
pub struct Unsent {
    pub to: String,
    pub because: String,
}

/// What stands in a mail server's reason in place of the address the mail was for.
pub const ADDRESS_LEFT_OUT: &str = "<the address>";

impl Unsent {
    /// A mail to the address that was not sent, for the reason the mail server gave.
    /// Where the reason repeats the address, the address is left out of it,
    /// as the reason is written to the log.
    pub fn told(to: String, because: impl Into<String>) -> Self {
        let because = because.into();
        let because = if to.is_empty() {
            because
        } else {
            because.replace(&to, ADDRESS_LEFT_OUT)
        };

        Self { to, because }
    }
}

impl fmt::Debug for Unsent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Unsent")
            .field("because", &self.because)
            .finish_non_exhaustive()
    }
}

/// Why a mailer cannot be made as it is set.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnfitMailer {
    #[error("{0} is no address to send mail from; write it as `Weaveling <mail@example.com>`")]
    FromAddress(String),
    #[error("the mail server {0} cannot be used: {1}")]
    Server(String, String),
}

#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, mail: Mail) -> Result<(), Unsent>;
}

/// Personal data: it writes each mail it is given into the log whole, with its address, subject and body.
/// A body can hold a name, a code, or a link that signs someone in.
/// So whoever reads the log can sign in as anyone a mail went to.
/// It is the one exception to keeping names, addresses, tokens and codes out of the log,
/// chosen only to try out an instance on one's own.
/// Kept: as long as whoever runs the instance keeps its log; Weaveling never cleans the log up.
pub struct LoggingMailer;

#[async_trait]
impl Mailer for LoggingMailer {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        tracing::info!(to = %mail.to, subject = %mail.subject, "[mail] {}", mail.body);

        Ok(())
    }
}

#[derive(Default)]
pub struct FakeMailbox {
    sent: Mutex<Vec<Mail>>,
}

impl FakeMailbox {
    pub fn sent_to(&self, to: &str) -> Vec<Mail> {
        self.sent
            .lock()
            .expect("the mailbox is not poisoned")
            .iter()
            .filter(|mail| mail.to == to)
            .cloned()
            .collect()
    }
}

#[async_trait]
impl Mailer for FakeMailbox {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        self.sent
            .lock()
            .expect("the mailbox is not poisoned")
            .push(mail);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_mail(to: &str) -> Mail {
        Mail {
            to: to.to_owned(),
            subject: "Your code".to_owned(),
            body: "123456".to_owned(),
            html: "<p>123456</p>".to_owned(),
            unsubscribe_link: None,
            caused_by: None,
        }
    }

    #[tokio::test]
    async fn the_fake_mailbox_keeps_each_mail_for_whom_it_was_sent() {
        // given: a fake mailbox
        let mailbox = FakeMailbox::default();

        // when: mail is sent to two people
        mailbox.send(a_mail("ada@example.com")).await.expect("sent");
        mailbox.send(a_mail("bea@example.com")).await.expect("sent");

        // then: each one's mail is kept for them
        assert_eq!(
            mailbox.sent_to("ada@example.com"),
            vec![a_mail("ada@example.com")]
        );
    }

    #[test]
    fn a_mail_tells_where_to_unsubscribe_only_where_it_may() {
        // given: a mail that may be unsubscribed from, and one that may not
        let may = Mail {
            unsubscribe_link: Some("https://weaveling.example/unsubscribe".to_owned()),
            ..a_mail("ada@example.com")
        };

        // expect: only the first tells where to unsubscribe
        assert_eq!(
            serde_json::to_value(&may).expect("a mail is plain data")["unsubscribe_link"],
            "https://weaveling.example/unsubscribe"
        );
        assert!(
            serde_json::to_value(a_mail("ada@example.com"))
                .expect("a mail is plain data")
                .get("unsubscribe_link")
                .is_none()
        );
    }

    #[test]
    fn a_mail_not_sent_never_tells_to_whom_it_was() {
        // given: a mail to ada that could not be sent
        let unsent = Unsent {
            to: "ada@example.com".to_owned(),
            because: "the server is down".to_owned(),
        };

        // expect: neither what is logged of it nor its debug form names her address
        assert!(!unsent.to_string().contains("ada@example.com"));
        assert!(!format!("{unsent:?}").contains("ada@example.com"));
        // and: it still says why
        assert!(unsent.to_string().contains("the server is down"));
    }

    #[tokio::test]
    async fn the_logging_mailer_never_fails() {
        // expect: sending through the logging mailer succeeds
        assert!(LoggingMailer.send(a_mail("ada@example.com")).await.is_ok());
    }
}
