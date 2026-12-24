use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use mailing::{
    DroppingMailer, LoggingMailer, Mail, Mailer, ResendKey, ResendMailer, SmtpMailer, SmtpServer,
    UnfitMailer, Unsent,
};
use thiserror::Error;

use crate::Accounts;
use crate::Setting;
use crate::settings::{Sending, Through, UnreadableSending};

pub const WEAVELING_MAIL_DROP: &str = "WEAVELING_MAIL_DROP";
pub const WEAVELING_MAIL_LOG: &str = "WEAVELING_MAIL_LOG";

/// Where mail goes.
/// Each mail is sent through a mail server, written as a file into a folder, written into the log when chosen for development, or sent nowhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mailing {
    Smtp { from: String, server: SmtpServer },
    Resend { from: String, key: ResendKey },
    Logged,
    Dropped { into: PathBuf },
    Nowhere,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Unmailable {
    #[error("{setting}; set it to on or off")]
    Unreadable { setting: Setting },
    #[error(transparent)]
    Sending(#[from] UnreadableSending),
    #[error("{0} and {1} are both set; mail is either sent or kept here, so set one of them")]
    Doubled(String, String),
    #[error(transparent)]
    Unfit(#[from] UnfitMailer),
    #[error(
        "accounts are on, but no mail would reach anyone: set a mail server ([mail] smtp_host, WEAVELING_MAIL_SMTP_HOST), a Resend key ([mail] resend_key, WEAVELING_MAIL_RESEND_KEY), the mail drop ([mail] drop, {WEAVELING_MAIL_DROP}), or, while developing, write mails to the log ([mail] log = true, {WEAVELING_MAIL_LOG}=on), codes and links in them; see weaveling.example.toml"
    )]
    Nowhere,
}

impl Mailing {
    pub fn chosen(
        drop: Option<Setting>,
        log: Option<Setting>,
        sending: Option<Sending>,
    ) -> Result<Self, Unmailable> {
        let Some(sending) = sending else {
            return Self::kept_here(drop, log);
        };
        if let Some(drop) = drop.filter(|drop| !drop.value.trim().is_empty()) {
            return Err(Unmailable::Doubled(sending.named_by, drop.source));
        }
        if let Some(log) = log
            && Self::kept_here(None, Some(log.clone()))? == Self::Logged
        {
            return Err(Unmailable::Doubled(sending.named_by, log.source));
        }

        Ok(match sending.through {
            Through::Smtp(server) => Self::Smtp {
                from: sending.from,
                server,
            },
            Through::Resend(key) => Self::Resend {
                from: sending.from,
                key,
            },
        })
    }

    fn kept_here(drop: Option<Setting>, log: Option<Setting>) -> Result<Self, Unmailable> {
        if let Some(into) = drop.filter(|drop| !drop.value.trim().is_empty()) {
            return Ok(Self::Dropped {
                into: into.value.into(),
            });
        }
        let Some(log) = log else {
            return Ok(Self::Nowhere);
        };

        match log.value.trim().to_lowercase().as_str() {
            "on" => Ok(Self::Logged),
            "off" | "" => Ok(Self::Nowhere),
            _ => Err(Unmailable::Unreadable { setting: log }),
        }
    }

    /// The mailing a server starts with, depending on whether it has accounts.
    /// A server with accounts needs its mail to reach someone.
    pub fn ready_for(self, accounts: Accounts) -> Result<Self, Unmailable> {
        match (accounts, &self) {
            (Accounts::On, Self::Nowhere) => Err(Unmailable::Nowhere),
            _ => Ok(self),
        }
    }

    /// The mailer every mail goes through.
    /// It is made within a Tokio runtime, as a mail server's connections are kept there.
    pub fn mailer(&self) -> Result<Arc<dyn Mailer>, Unmailable> {
        Ok(match self {
            Self::Smtp { from, server } => Arc::new(SmtpMailer::sending(from, server.clone())?),
            Self::Resend { from, key } => Arc::new(ResendMailer::sending(from, key)?),
            Self::Logged => Arc::new(LoggingMailer),
            Self::Dropped { into } => Arc::new(DroppingMailer::into(into)),
            Self::Nowhere => Arc::new(Unmailed),
        })
    }
}

impl Display for Mailing {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Resend { from, .. } => write!(f, "mails sent as {from} through Resend"),
            Self::Smtp { from, server } => {
                write!(f, "mails sent as {from} through {} by SMTP", server.host)
            }
            Self::Logged => write!(f, "mails written to the log"),
            Self::Dropped { into } => write!(f, "mails dropped into {}", into.display()),
            Self::Nowhere => write!(f, "no mails sent"),
        }
    }
}

/// Sends nothing and refuses each mail.
/// It is used when mail is not set up to go anywhere.
struct Unmailed;

#[async_trait]
impl Mailer for Unmailed {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        Err(Unsent {
            to: mail.to,
            because: "nothing is set for mail to go anywhere".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop(value: &str) -> Option<Setting> {
        Some(Setting::new(WEAVELING_MAIL_DROP, value))
    }

    fn log(value: &str) -> Option<Setting> {
        Some(Setting::new(WEAVELING_MAIL_LOG, value))
    }

    #[test]
    fn nothing_set_sends_mail_nowhere() {
        // expect: nothing set, or a drop left blank, sends mail nowhere
        assert_eq!(Mailing::chosen(None, None, None), Ok(Mailing::Nowhere));
        assert_eq!(
            Mailing::chosen(drop("  "), None, None),
            Ok(Mailing::Nowhere)
        );
        // and: so does the log turned off
        assert_eq!(
            Mailing::chosen(None, log("off"), None),
            Ok(Mailing::Nowhere)
        );
    }

    #[test]
    fn a_drop_named_keeps_each_mail_there_whatever_the_log() {
        // expect: a named drop keeps each mail there
        for logged in [None, log("on")] {
            assert_eq!(
                Mailing::chosen(drop("target/mails"), logged, None),
                Ok(Mailing::Dropped {
                    into: PathBuf::from("target/mails")
                })
            );
        }
    }

    #[test]
    fn mail_goes_to_the_log_only_when_chosen_so() {
        // expect: the log turned on writes mail to it
        assert_eq!(
            Mailing::chosen(None, log(" On "), None),
            Ok(Mailing::Logged)
        );
        // and: anything else is refused, saying where it was set
        assert_eq!(
            Mailing::chosen(None, log("yes"), None),
            Err(Unmailable::Unreadable {
                setting: Setting::new(WEAVELING_MAIL_LOG, "yes")
            })
        );
    }

    #[test]
    fn a_server_with_accounts_starts_only_with_mail_reaching_someone() {
        // expect: with accounts, mail going nowhere is refused
        assert_eq!(
            Mailing::Nowhere.ready_for(Accounts::On),
            Err(Unmailable::Nowhere)
        );
        // and: the log or a drop is fine
        assert_eq!(Mailing::Logged.ready_for(Accounts::On), Ok(Mailing::Logged));
        // and: without accounts, nothing needs to be sent
        assert_eq!(
            Mailing::Nowhere.ready_for(Accounts::Off),
            Ok(Mailing::Nowhere)
        );
    }

    fn a_server() -> SmtpServer {
        SmtpServer {
            host: "smtp.weaveling.example".to_owned(),
            port: None,
            security: mailing::Security::Tls,
            login: None,
        }
    }

    fn an_smtp_server() -> Option<Sending> {
        Some(Sending {
            from: "Weaveling <mail@weaveling.example>".to_owned(),
            through: Through::Smtp(a_server()),
            named_by: "WEAVELING_MAIL_SMTP_HOST".to_owned(),
        })
    }

    fn resend() -> Option<Sending> {
        Some(Sending {
            from: "Weaveling <mail@weaveling.example>".to_owned(),
            through: Through::Resend(ResendKey::new("re_secret")),
            named_by: "WEAVELING_MAIL_RESEND_KEY".to_owned(),
        })
    }

    #[test]
    fn a_mail_server_set_sends_every_mail_through_it() {
        // expect: a mail server set sends mail through it, the log turned off or not
        for logged in [None, log("off")] {
            assert_eq!(
                Mailing::chosen(None, logged, an_smtp_server()),
                Ok(Mailing::Smtp {
                    from: "Weaveling <mail@weaveling.example>".to_owned(),
                    server: a_server(),
                })
            );
        }
    }

    #[test]
    fn resend_set_sends_every_mail_through_it() {
        // expect: a resend key set sends mail through resend
        assert_eq!(
            Mailing::chosen(None, log("off"), resend()),
            Ok(Mailing::Resend {
                from: "Weaveling <mail@weaveling.example>".to_owned(),
                key: ResendKey::new("re_secret"),
            })
        );
        // and: beside a drop it is refused, naming both
        assert_eq!(
            Mailing::chosen(drop("target/mails"), None, resend()),
            Err(Unmailable::Doubled(
                "WEAVELING_MAIL_RESEND_KEY".to_owned(),
                WEAVELING_MAIL_DROP.to_owned()
            ))
        );
    }

    #[test]
    fn a_mail_server_set_beside_a_drop_or_the_log_stops_the_start() {
        // expect: a mail server and a drop together are refused, naming both
        assert_eq!(
            Mailing::chosen(drop("target/mails"), None, an_smtp_server()),
            Err(Unmailable::Doubled(
                "WEAVELING_MAIL_SMTP_HOST".to_owned(),
                WEAVELING_MAIL_DROP.to_owned()
            ))
        );
        // and: so are a mail server and the log turned on
        assert_eq!(
            Mailing::chosen(None, log("on"), an_smtp_server()),
            Err(Unmailable::Doubled(
                "WEAVELING_MAIL_SMTP_HOST".to_owned(),
                WEAVELING_MAIL_LOG.to_owned()
            ))
        );
    }

    #[tokio::test]
    async fn a_mail_server_is_sent_through_only_as_an_address() {
        // given: a mail server set to send as something that is no address
        let through_smtp = Mailing::Smtp {
            from: "Weaveling".to_owned(),
            server: a_server(),
        };
        let through_resend = Mailing::Resend {
            from: "Weaveling".to_owned(),
            key: ResendKey::new("re_secret"),
        };

        // expect: no mailer is made of either
        for mailing in [through_smtp, through_resend] {
            assert_eq!(
                mailing.mailer().err(),
                Some(Unmailable::Unfit(UnfitMailer::FromAddress(
                    "Weaveling".to_owned()
                )))
            );
        }
    }
}
