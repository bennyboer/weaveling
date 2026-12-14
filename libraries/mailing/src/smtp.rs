use std::error::Error;
use std::fmt::{self, Debug, Display, Formatter};

use async_trait::async_trait;
use lettre::message::header::{ContentType, Header, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use thiserror::Error;

use crate::{LOGO, LOGO_CONTENT_ID, Mail, Mailer, Unsent};

/// What the instance is called after the name of whoever caused a mail, where `[mail] from` gives it no name.
const UNNAMED_INSTANCE: &str = "Weaveling";

/// How the mailer talks to the mail server.
/// `Tls` speaks TLS from the start, usually at port 465.
/// `StartTls` begins in plain text and insists on TLS before anything is sent, usually at port 587.
/// `Plain` never uses TLS, so whoever listens in reads every mail; only for a mail server on the same machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Tls,
    StartTls,
    Plain,
}

/// The mail server every mail is handed to.
/// Without a port, the usual one for its security is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpServer {
    pub host: String,
    pub port: Option<u16>,
    pub security: Security,
    pub login: Option<SmtpLogin>,
}

/// The user and password the mail server is signed in to with.
/// The password never shows when the login is printed.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpLogin {
    pub user: String,
    pub password: String,
}

impl Debug for SmtpLogin {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpLogin")
            .field("user", &self.user)
            .field("password", &"…")
            .finish()
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnfitSmtp {
    #[error("{0} is no address to send mail from; write it as `Weaveling <mail@example.com>`")]
    FromAddress(String),
    #[error("the mail server {0} cannot be used: {1}")]
    Server(String, String),
}

/// Sends every mail through a mail server by SMTP, as plain text and HTML together.
/// The HTML goes with the logo attached inline, named by `LOGO_CONTENT_ID`.
/// Every mail goes from the instance's own address, as `[mail] from` names it.
pub struct SmtpMailer<T = AsyncSmtpTransport<Tokio1Executor>> {
    from: Mailbox,
    transport: T,
}

impl SmtpMailer {
    /// A mailer sending from the instance's own address, `from`, through the server.
    /// Nothing is sent and the server is not reached until the first mail.
    /// It is made within a Tokio runtime, as it keeps its connections to the server in a pool there.
    pub fn sending(from: &str, through: SmtpServer) -> Result<Self, UnfitSmtp> {
        let from = crate::smtp::from_address(from)?;
        let unfit = |why: lettre::transport::smtp::Error| {
            UnfitSmtp::Server(through.host.clone(), why.to_string())
        };
        let mut builder = match through.security {
            Security::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&through.host),
            Security::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&through.host)
            }
            Security::Plain => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
                &through.host,
            )),
        }
        .map_err(unfit)?;
        if let Some(port) = through.port {
            builder = builder.port(port);
        }
        if let Some(login) = through.login {
            builder = builder.credentials(Credentials::new(login.user, login.password));
        }

        Ok(Self {
            from,
            transport: builder.build(),
        })
    }
}

impl<T> SmtpMailer<T> {
    /// Whom a mail goes out as: the instance, as `[mail] from` names it,
    /// or, where someone caused the mail, them via the instance.
    /// The address is always the instance's own, so the mail is never sent as them.
    fn sent_as(&self, caused_by: Option<&str>) -> Mailbox {
        match caused_by.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => Mailbox::new(
                Some(format!(
                    "{name} via {}",
                    self.from.name.as_deref().unwrap_or(UNNAMED_INSTANCE)
                )),
                self.from.email.clone(),
            ),
            None => self.from.clone(),
        }
    }

    fn message(&self, mail: Mail) -> Result<Message, Unsent> {
        let unsent = |because: String| Unsent {
            to: mail.to.clone(),
            because,
        };
        let to: Mailbox = mail
            .to
            .parse()
            .map_err(|_| unsent("it is no address mail can be sent to".to_owned()))?;
        let mut message = Message::builder()
            .from(self.sent_as(mail.caused_by.as_deref()))
            .to(to)
            .subject(mail.subject.clone());
        if let Some(link) = mail.unsubscribe_link.clone() {
            message = message
                .header(ListUnsubscribe(link))
                .header(ListUnsubscribePost);
        }
        let logo = Attachment::new_inline(LOGO_CONTENT_ID.to_owned()).body(
            LOGO.to_vec(),
            ContentType::parse("image/png").expect("image/png is a content type"),
        );

        message
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::plain(mail.body.clone()))
                    .multipart(
                        MultiPart::related()
                            .singlepart(SinglePart::html(mail.html.clone()))
                            .singlepart(logo),
                    ),
            )
            .map_err(|why| unsent(why.to_string()))
    }
}

#[async_trait]
impl<T> Mailer for SmtpMailer<T>
where
    T: AsyncTransport + Send + Sync,
    T::Error: Display,
{
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        let to = mail.to.clone();
        let message = self.message(mail)?;
        self.transport.send(message).await.map_err(|why| Unsent {
            to,
            because: why.to_string(),
        })?;

        Ok(())
    }
}

fn from_address(from: &str) -> Result<Mailbox, UnfitSmtp> {
    from.trim()
        .parse()
        .map_err(|_| UnfitSmtp::FromAddress(from.to_owned()))
}

/// Where a mail program unsubscribes the recipient, as RFC 2369 asks.
#[derive(Clone)]
struct ListUnsubscribe(String);

impl Header for ListUnsubscribe {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe")
    }

    fn parse(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self(
            s.trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_owned(),
        ))
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), format!("<{}>", self.0))
    }
}

/// That the link unsubscribes with one click, as RFC 8058 asks.
#[derive(Clone)]
struct ListUnsubscribePost;

impl Header for ListUnsubscribePost {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe-Post")
    }

    fn parse(_: &str) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self)
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "List-Unsubscribe=One-Click".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use lettre::transport::stub::AsyncStubTransport;

    use super::*;

    fn through(transport: AsyncStubTransport) -> SmtpMailer<AsyncStubTransport> {
        SmtpMailer {
            from: crate::smtp::from_address("Weaveling <mail@weaveling.example>")
                .expect("an address to send from"),
            transport,
        }
    }

    fn a_mail() -> Mail {
        Mail {
            to: "ada@example.com".to_owned(),
            subject: "Your Weaveling code".to_owned(),
            body: "Your code is 123456.".to_owned(),
            html: "<p>Your code is 123456.</p>".to_owned(),
            unsubscribe_link: None,
            caused_by: None,
        }
    }

    async fn sent(transport: &AsyncStubTransport) -> String {
        let messages = transport.messages().await;
        assert_eq!(messages.len(), 1, "one mail should have been sent");

        messages[0].1.clone()
    }

    fn at(sent: &str, part: &str) -> usize {
        sent.find(part)
            .unwrap_or_else(|| panic!("the mail should hold {part}:\n{sent}"))
    }

    #[tokio::test]
    async fn a_mail_goes_from_the_instance_to_its_address() {
        // given: a mailer sending as Weaveling
        let transport = AsyncStubTransport::new_ok();
        let mailer = through(transport.clone());

        // when: a mail is sent to ada
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: it goes from Weaveling to ada, with its subject
        let messages = transport.messages().await;
        let (envelope, sent) = &messages[0];
        assert_eq!(
            envelope.from().map(ToString::to_string),
            Some("mail@weaveling.example".to_owned())
        );
        assert_eq!(
            envelope
                .to()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            vec!["ada@example.com".to_owned()]
        );
        at(sent, "From: Weaveling <mail@weaveling.example>");
        at(sent, "To: ada@example.com");
        at(sent, "Subject: Your Weaveling code");
    }

    #[tokio::test]
    async fn a_mail_someone_caused_goes_as_them_via_the_instance_from_its_own_address() {
        // given: a mailer sending as Weaveling, and one sending as an address alone
        let named = AsyncStubTransport::new_ok();
        let unnamed = AsyncStubTransport::new_ok();
        let unnamed_mailer = SmtpMailer {
            from: crate::smtp::from_address("mail@weaveling.example")
                .expect("an address to send from"),
            transport: unnamed.clone(),
        };

        // when: a mail ada caused is sent through both
        let caused = Mail {
            caused_by: Some("Ada Lovelace".to_owned()),
            ..a_mail()
        };
        through(named.clone())
            .send(caused.clone())
            .await
            .expect("sending should succeed");
        unnamed_mailer
            .send(caused)
            .await
            .expect("sending should succeed");

        // then: each goes as ada via the instance, from the instance's own address
        at(
            &sent(&named).await,
            "From: \"Ada Lovelace via Weaveling\" <mail@weaveling.example>",
        );
        at(
            &sent(&unnamed).await,
            "From: \"Ada Lovelace via Weaveling\" <mail@weaveling.example>",
        );
    }

    #[tokio::test]
    async fn a_name_that_causes_a_mail_adds_no_header_of_its_own() {
        // given: a mailer
        let transport = AsyncStubTransport::new_ok();
        let mailer = through(transport.clone());

        // when: a mail is sent for someone whose name tries to add a header
        mailer
            .send(Mail {
                caused_by: Some("Ada\r\nBcc: eve@example.com".to_owned()),
                ..a_mail()
            })
            .await
            .expect("sending should succeed");

        // then: no header but those the mail has
        let sent = sent(&transport).await;
        assert!(!sent.lines().any(|line| line.starts_with("Bcc:")), "{sent}");
        let messages = transport.messages().await;
        assert_eq!(
            messages[0]
                .0
                .to()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            vec!["ada@example.com".to_owned()]
        );
    }

    #[tokio::test]
    async fn a_mail_goes_as_plain_text_and_as_html_with_the_logo_inline() {
        // given: a mailer
        let transport = AsyncStubTransport::new_ok();
        let mailer = through(transport.clone());

        // when: a mail is sent
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: the plain text comes first, then the HTML beside the logo it names
        let sent = sent(&transport).await;
        let alternative = at(&sent, "multipart/alternative");
        let plain = at(&sent, "text/plain");
        let related = at(&sent, "multipart/related");
        let html = at(&sent, "text/html");
        let logo = at(&sent, "image/png");
        assert!(alternative < plain && plain < related && related < html && html < logo);
        at(&sent, "Your code is 123456.");
        at(&sent, "<p>Your code is 123456.</p>");
        at(&sent, "Content-ID: <weaveling-logo>");
        at(&sent, "Content-Disposition: inline");
    }

    #[tokio::test]
    async fn a_mail_tells_mail_programs_how_to_unsubscribe_only_where_it_may() {
        // given: a mailer
        let transport = AsyncStubTransport::new_ok();
        let mailer = through(transport.clone());

        // when: a notice is sent that may be unsubscribed from
        mailer
            .send(Mail {
                unsubscribe_link: Some("https://weaveling.example/unsubscribe#t".to_owned()),
                ..a_mail()
            })
            .await
            .expect("sending should succeed");
        // and: a code that may not
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: only the notice tells where, by one click
        let messages = transport.messages().await;
        at(
            &messages[0].1,
            "List-Unsubscribe: <https://weaveling.example/unsubscribe#t>",
        );
        at(
            &messages[0].1,
            "List-Unsubscribe-Post: List-Unsubscribe=One-Click",
        );
        assert!(!messages[1].1.contains("List-Unsubscribe"));
    }

    #[tokio::test]
    async fn a_mail_to_no_address_is_unsent() {
        // given: a mailer
        let transport = AsyncStubTransport::new_ok();
        let mailer = through(transport.clone());

        // when: a mail is sent to something that is no address
        let sending = mailer
            .send(Mail {
                to: "ada at example".to_owned(),
                ..a_mail()
            })
            .await;

        // then: it is unsent, and nothing reached the server
        assert_eq!(
            sending.map_err(|unsent| unsent.to),
            Err("ada at example".to_owned())
        );
        assert!(transport.messages().await.is_empty());
    }

    #[tokio::test]
    async fn a_mail_the_server_refuses_is_unsent() {
        // given: a server refusing every mail
        let mailer = through(AsyncStubTransport::new_error());

        // when: a mail is sent
        let sending = mailer.send(a_mail()).await;

        // then: it is unsent
        assert_eq!(
            sending.map_err(|unsent| unsent.to),
            Err("ada@example.com".to_owned())
        );
    }

    #[tokio::test]
    async fn a_mailer_sends_only_from_an_address() {
        // given: a server
        let server = SmtpServer {
            host: "smtp.weaveling.example".to_owned(),
            port: None,
            security: Security::Tls,
            login: None,
        };

        // expect: a from that is no address is refused
        assert_eq!(
            SmtpMailer::sending("Weaveling", server.clone()).err(),
            Some(UnfitSmtp::FromAddress("Weaveling".to_owned()))
        );
        // and: one that is is taken, with or without a name
        for from in [
            "Weaveling <mail@weaveling.example>",
            " mail@weaveling.example ",
        ] {
            assert!(SmtpMailer::sending(from, server.clone()).is_ok());
        }
    }

    #[test]
    fn a_login_never_shows_its_password() {
        // given: a login
        let login = SmtpLogin {
            user: "resend".to_owned(),
            password: "re_secret".to_owned(),
        };

        // expect: printing it shows the user, never the password
        let printed = format!("{login:?}");
        assert!(printed.contains("resend"));
        assert!(!printed.contains("re_secret"));
    }
}
