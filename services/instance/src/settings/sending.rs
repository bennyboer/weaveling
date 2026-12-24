use mailing::{ResendKey, Security, SmtpLogin, SmtpServer};
use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_MAIL_FROM: &str = "WEAVELING_MAIL_FROM";
pub const WEAVELING_MAIL_SMTP_HOST: &str = "WEAVELING_MAIL_SMTP_HOST";
pub const WEAVELING_MAIL_SMTP_PORT: &str = "WEAVELING_MAIL_SMTP_PORT";
pub const WEAVELING_MAIL_SMTP_SECURITY: &str = "WEAVELING_MAIL_SMTP_SECURITY";
pub const WEAVELING_MAIL_SMTP_USER: &str = "WEAVELING_MAIL_SMTP_USER";
pub const WEAVELING_MAIL_SMTP_PASSWORD: &str = "WEAVELING_MAIL_SMTP_PASSWORD";
pub const WEAVELING_MAIL_SMTP_PASSWORD_FILE: &str = "WEAVELING_MAIL_SMTP_PASSWORD_FILE";
pub const WEAVELING_MAIL_RESEND_KEY: &str = "WEAVELING_MAIL_RESEND_KEY";
pub const WEAVELING_MAIL_RESEND_KEY_FILE: &str = "WEAVELING_MAIL_RESEND_KEY_FILE";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableSending {
    #[error(
        "{0} and {1} are both set; mail is sent either through a mail server or through Resend, so set one of them"
    )]
    BothWays(String, String),
    #[error(
        "{0} is set, but no mail server is named; set its host too ([mail] smtp_host, {WEAVELING_MAIL_SMTP_HOST})"
    )]
    NoHost(String),
    #[error(
        "{0} is set, but not the address mail is sent from; set it too ([mail] from, {WEAVELING_MAIL_FROM}), such as `Weaveling <mail@example.com>`"
    )]
    NoFromAddress(String),
    #[error("{0}; set it to the port the mail server listens at, such as 465 or 587")]
    Port(Setting),
    #[error("{0}; set it to tls, starttls or plain")]
    Security(Setting),
    #[error(
        "{0}, but the mail server {1} is not on this machine; plain sends every mail and the password unencrypted, so it is only for localhost, 127.0.0.1 or ::1"
    )]
    PlainAway(Setting, String),
    #[error(
        "{0} is set, but not the user; the mail server is signed in to with both ([mail] smtp_user, {WEAVELING_MAIL_SMTP_USER})"
    )]
    NoUser(String),
    #[error(
        "{0} is set, but not the password; the mail server is signed in to with both ([mail] smtp_password or smtp_password_file, {WEAVELING_MAIL_SMTP_PASSWORD} or {WEAVELING_MAIL_SMTP_PASSWORD_FILE})"
    )]
    NoPassword(String),
}

/// How mail is sent, as set: from the instance's own address, through a mail server or through Resend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sending {
    pub from: String,
    pub through: Through,
    /// Where the way it is sent was named, so a refusal can say so.
    pub named_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Through {
    Smtp(SmtpServer),
    Resend(ResendKey),
}

impl Settings {
    pub(crate) fn sending(&self) -> Result<Option<Sending>, UnreadableSending> {
        let (through, named_by) = match (self.smtp()?, &self.mail_resend_key) {
            (Some((_, host)), Some(key)) => {
                return Err(UnreadableSending::BothWays(host, key.source.clone()));
            }
            (Some((server, host)), None) => (Through::Smtp(server), host),
            (None, Some(key)) => (
                Through::Resend(ResendKey::new(key.value.trim())),
                key.source.clone(),
            ),
            (None, None) => return Ok(None),
        };
        let Some(from) = &self.mail_from else {
            return Err(UnreadableSending::NoFromAddress(named_by));
        };

        Ok(Some(Sending {
            from: from.value.trim().to_owned(),
            through,
            named_by,
        }))
    }

    /// The mail server as set, and where its host was named.
    fn smtp(&self) -> Result<Option<(SmtpServer, String)>, UnreadableSending> {
        let Some(host) = &self.mail_smtp_host else {
            return match [
                &self.mail_smtp_port,
                &self.mail_smtp_security,
                &self.mail_smtp_user,
                &self.mail_smtp_password,
            ]
            .into_iter()
            .flatten()
            .next()
            {
                Some(set) => Err(UnreadableSending::NoHost(set.source.clone())),
                None => Ok(None),
            };
        };
        let name = host.value.trim().to_owned();
        let security = match &self.mail_smtp_security {
            None => Security::Tls,
            Some(setting) => {
                let security = crate::settings::sending::security(setting)?;
                if security == Security::Plain && !crate::settings::sending::on_this_machine(&name)
                {
                    return Err(UnreadableSending::PlainAway(setting.clone(), name));
                }
                security
            }
        };
        let port = self
            .mail_smtp_port
            .as_ref()
            .map(|setting| {
                setting
                    .value
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)
                    .ok_or_else(|| UnreadableSending::Port(setting.clone()))
            })
            .transpose()?;
        let login = match (&self.mail_smtp_user, &self.mail_smtp_password) {
            (Some(user), Some(password)) => Some(SmtpLogin {
                user: user.value.trim().to_owned(),
                password: password.value.clone(),
            }),
            (None, None) => None,
            (Some(user), None) => return Err(UnreadableSending::NoPassword(user.source.clone())),
            (None, Some(password)) => {
                return Err(UnreadableSending::NoUser(password.source.clone()));
            }
        };

        Ok(Some((
            SmtpServer {
                host: name,
                port,
                security,
                login,
            },
            host.source.clone(),
        )))
    }
}

fn security(setting: &Setting) -> Result<Security, UnreadableSending> {
    match setting.value.trim().to_lowercase().as_str() {
        "tls" => Ok(Security::Tls),
        "starttls" => Ok(Security::StartTls),
        "plain" => Ok(Security::Plain),
        _ => Err(UnreadableSending::Security(setting.clone())),
    }
}

fn on_this_machine(host: &str) -> bool {
    matches!(
        host.to_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1" | "[::1]"
    )
}
