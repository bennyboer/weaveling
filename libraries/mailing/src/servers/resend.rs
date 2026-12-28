use std::fmt::{self, Debug, Formatter};

use async_trait::async_trait;
use resend_rs::types::{CreateAttachment, CreateEmailBaseOptions};
use resend_rs::{Config, ConfigBuilder, Resend};

use crate::servers::from::FromAddress;
use crate::{LOGO, LOGO_CONTENT_ID, Mail, Mailer, UnfitMailer, Unsent};

/// The key Resend's API is called with.
/// It never shows when printed.
#[derive(Clone, PartialEq, Eq)]
pub struct ResendKey(String);

impl ResendKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }
}

impl Debug for ResendKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ResendKey(…)")
    }
}

/// Sends every mail through Resend's API, as plain text and HTML together.
/// The HTML goes with the logo attached inline, named by `LOGO_CONTENT_ID`.
/// Every mail goes from the instance's own address, as `[mail] from` names it, which Resend must let it send from.
pub struct ResendMailer {
    from: FromAddress,
    resend: Resend,
}

impl ResendMailer {
    /// A mailer sending from the instance's own address, `from`, through Resend with the key.
    /// Resend is not called until the first mail.
    pub fn sending(from: &str, key: &ResendKey) -> Result<Self, UnfitMailer> {
        Ok(Self::through(
            FromAddress::parsed(from)?,
            Config::builder(&key.0),
        ))
    }

    fn through(from: FromAddress, config: ConfigBuilder) -> Self {
        Self {
            from,
            resend: Resend::with_config(config.build()),
        }
    }

    fn email(&self, mail: Mail) -> CreateEmailBaseOptions {
        let logo = CreateAttachment::from_content(LOGO.to_vec())
            .with_filename("weaveling-logo.png")
            .with_content_type("image/png")
            .with_content_id(LOGO_CONTENT_ID);
        let email = CreateEmailBaseOptions::new(
            self.from.sent_as(mail.caused_by.as_deref()).to_string(),
            [mail.to],
            mail.subject,
        )
        .with_text(&mail.body)
        .with_html(&mail.html)
        .with_attachment(logo);

        match mail.unsubscribe_link {
            Some(link) => email
                .with_header("List-Unsubscribe", &format!("<{link}>"))
                .with_header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click"),
            None => email,
        }
    }
}

#[async_trait]
impl Mailer for ResendMailer {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        let to = mail.to.clone();
        let sending = self.resend.emails.send(self.email(mail));
        match tokio::time::timeout(crate::SENDING_TAKES_AT_MOST, sending).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(why)) => Err(Unsent::told(to, why.to_string())),
            Err(_) => Err(Unsent::told(
                to,
                format!(
                    "Resend did not answer within {} seconds",
                    crate::SENDING_TAKES_AT_MOST.as_secs()
                ),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};

    use super::*;

    /// What Resend was asked: the key it was called with and the mail it was given.
    #[derive(Default, Clone)]
    struct Asked(Arc<Mutex<Vec<(String, Value)>>>);

    impl Asked {
        fn all(&self) -> Vec<(String, Value)> {
            self.0.lock().expect("not poisoned").clone()
        }

        fn only(&self) -> Value {
            let all = self.all();
            assert_eq!(all.len(), 1, "Resend should have been asked once");

            all[0].1.clone()
        }
    }

    /// A mailer whose Resend answers each call with the status, writing down what it was asked.
    fn answering(status: u16, answer: &'static str) -> (ResendMailer, Asked) {
        let asked = Asked::default();
        let writing = asked.clone();
        let config = Config::builder("re_secret")
            .base_url("https://resend.weaveling.example".parse().expect("a URL"))
            .rate_limit(None)
            .request_executor(move |request: reqwest::Request| {
                let key = request
                    .headers()
                    .get("authorization")
                    .and_then(|key| key.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                let email = request
                    .body()
                    .and_then(|body| body.as_bytes())
                    .map(|body| serde_json::from_slice(body).expect("the mail as JSON"))
                    .unwrap_or_default();
                writing.0.lock().expect("not poisoned").push((key, email));
                let response = http::Response::builder()
                    .status(status)
                    .header("content-type", "application/json")
                    .body(answer)
                    .expect("a response");

                async move { Ok(reqwest::Response::from(response)) }
            });
        let mailer = ResendMailer::through(
            FromAddress::parsed("Weaveling <mail@weaveling.example>")
                .expect("an address to send from"),
            config,
        );

        (mailer, asked)
    }

    /// A mailer whose Resend never answers.
    fn unanswering() -> ResendMailer {
        let config = Config::builder("re_secret")
            .base_url("https://resend.weaveling.example".parse().expect("a URL"))
            .rate_limit(None)
            .request_executor(|_: reqwest::Request| async {
                std::future::pending::<()>().await;

                Ok(reqwest::Response::from(http::Response::new("")))
            });

        ResendMailer::through(
            FromAddress::parsed("Weaveling <mail@weaveling.example>")
                .expect("an address to send from"),
            config,
        )
    }

    fn sent() -> (ResendMailer, Asked) {
        crate::servers::resend::tests::answering(200, r#"{"id":"mail_1"}"#)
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

    #[tokio::test(start_paused = true)]
    async fn a_mail_resend_does_not_answer_is_given_up_after_a_while() {
        // given: Resend, never answering
        let mailer = crate::servers::resend::tests::unanswering();

        // when: a mail is sent
        let sent = mailer.send(a_mail()).await;

        // then: it is given up as not sent, rather than waited on for ever
        let unsent = sent.expect_err("a mail Resend never answers is not sent");
        assert_eq!(unsent.to, "ada@example.com");
        assert!(
            unsent.because.contains("did not answer"),
            "{}",
            unsent.because
        );
    }

    #[tokio::test]
    async fn a_mail_goes_to_resend_with_the_key_from_the_instance_to_its_address() {
        // given: a mailer
        let (mailer, asked) = crate::servers::resend::tests::sent();

        // when: a mail is sent to ada
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: resend is called with the key, given the mail from the instance to ada
        let all = asked.all();
        assert_eq!(all[0].0, "Bearer re_secret");
        let email = asked.only();
        assert_eq!(email["from"], "Weaveling <mail@weaveling.example>");
        assert_eq!(email["to"], json!(["ada@example.com"]));
        assert_eq!(email["subject"], "Your Weaveling code");
    }

    #[tokio::test]
    async fn a_mail_goes_as_plain_text_and_as_html_with_the_logo_inline() {
        // given: a mailer
        let (mailer, asked) = crate::servers::resend::tests::sent();

        // when: a mail is sent
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: it goes as plain text and HTML, the logo attached under the name the HTML shows it by
        let email = asked.only();
        assert_eq!(email["text"], "Your code is 123456.");
        assert_eq!(email["html"], "<p>Your code is 123456.</p>");
        let logo = &email["attachments"][0];
        assert_eq!(logo["content_id"], "weaveling-logo");
        assert_eq!(logo["content_type"], "image/png");
        assert_eq!(logo["filename"], "weaveling-logo.png");
        assert_eq!(email["attachments"].as_array().map(Vec::len), Some(1));
    }

    #[tokio::test]
    async fn a_mail_someone_caused_goes_as_them_via_the_instance() {
        // given: a mailer
        let (mailer, asked) = crate::servers::resend::tests::sent();

        // when: a mail ada caused is sent
        mailer
            .send(Mail {
                caused_by: Some("Ada Lovelace".to_owned()),
                ..a_mail()
            })
            .await
            .expect("sending should succeed");

        // then: it goes as ada via the instance, from its own address
        assert_eq!(
            asked.only()["from"],
            "Ada Lovelace via Weaveling <mail@weaveling.example>"
        );
    }

    #[tokio::test]
    async fn a_mail_tells_mail_programs_how_to_unsubscribe_only_where_it_may() {
        // given: a mailer
        let (mailer, asked) = crate::servers::resend::tests::sent();

        // when: a notice is sent that may be unsubscribed from, and a code that may not
        mailer
            .send(Mail {
                unsubscribe_link: Some("https://weaveling.example/unsubscribe#t".to_owned()),
                ..a_mail()
            })
            .await
            .expect("sending should succeed");
        mailer.send(a_mail()).await.expect("sending should succeed");

        // then: only the notice tells where, by one click
        let all = asked.all();
        assert_eq!(
            all[0].1["headers"],
            json!({
                "List-Unsubscribe": "<https://weaveling.example/unsubscribe#t>",
                "List-Unsubscribe-Post": "List-Unsubscribe=One-Click",
            })
        );
        assert!(all[1].1.get("headers").is_none_or(Value::is_null));
    }

    #[tokio::test]
    async fn a_mail_resend_refuses_is_unsent() {
        // given: resend refusing the mail
        let (mailer, _) = crate::servers::resend::tests::answering(
            422,
            r#"{"statusCode":422,"name":"validation_error","message":"The from domain is not verified."}"#,
        );

        // when: a mail is sent
        let sending = mailer.send(a_mail()).await;

        // then: it is unsent, saying why
        let unsent = sending.expect_err("resend refused it");
        assert_eq!(unsent.to, "ada@example.com");
        assert!(
            unsent.because.contains("The from domain is not verified."),
            "{}",
            unsent.because
        );
    }

    #[tokio::test]
    async fn a_reason_repeating_the_address_leaves_it_out() {
        // given: resend refusing the mail, naming the address it was for
        let (mailer, _) = crate::servers::resend::tests::answering(
            422,
            r#"{"statusCode":422,"name":"validation_error","message":"Invalid `to` field: ada@example.com is suppressed."}"#,
        );

        // when: a mail is sent
        let sending = mailer.send(a_mail()).await;

        // then: it is unsent for the address, and the reason, which is logged, does not name it
        let unsent = sending.expect_err("resend refused it");
        assert_eq!(unsent.to, "ada@example.com");
        assert!(
            !unsent.because.contains("ada@example.com"),
            "{}",
            unsent.because
        );
        assert!(
            unsent
                .because
                .contains("Invalid `to` field: <the address> is suppressed."),
            "{}",
            unsent.because
        );
    }

    #[test]
    fn a_key_never_shows() {
        // expect: printing a key never shows it
        assert!(!format!("{:?}", ResendKey::new("re_secret")).contains("re_secret"));
    }
}
