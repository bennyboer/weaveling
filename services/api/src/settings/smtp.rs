use mailing::{Security, SmtpLogin, SmtpServer};
use thiserror::Error;

use super::{Setting, Settings};

pub const WEAVELING_MAIL_FROM: &str = "WEAVELING_MAIL_FROM";
pub const WEAVELING_MAIL_SMTP_HOST: &str = "WEAVELING_MAIL_SMTP_HOST";
pub const WEAVELING_MAIL_SMTP_PORT: &str = "WEAVELING_MAIL_SMTP_PORT";
pub const WEAVELING_MAIL_SMTP_SECURITY: &str = "WEAVELING_MAIL_SMTP_SECURITY";
pub const WEAVELING_MAIL_SMTP_USER: &str = "WEAVELING_MAIL_SMTP_USER";
pub const WEAVELING_MAIL_SMTP_PASSWORD: &str = "WEAVELING_MAIL_SMTP_PASSWORD";
pub const WEAVELING_MAIL_SMTP_PASSWORD_FILE: &str = "WEAVELING_MAIL_SMTP_PASSWORD_FILE";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableSmtp {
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

/// The mail server mail is sent through, as set, and the instance's own address it is sent from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Smtp {
    pub from: String,
    pub server: SmtpServer,
    /// Where the server was named, so a refusal can say so.
    pub named_by: String,
}

impl Settings {
    pub(crate) fn smtp(&self) -> Result<Option<Smtp>, UnreadableSmtp> {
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
                Some(set) => Err(UnreadableSmtp::NoHost(set.source.clone())),
                None => Ok(None),
            };
        };
        let Some(from) = &self.mail_from else {
            return Err(UnreadableSmtp::NoFromAddress(host.source.clone()));
        };
        let name = host.value.trim().to_owned();
        let security = match &self.mail_smtp_security {
            None => Security::Tls,
            Some(setting) => {
                let security = crate::settings::smtp::security(setting)?;
                if security == Security::Plain && !crate::settings::smtp::on_this_machine(&name) {
                    return Err(UnreadableSmtp::PlainAway(setting.clone(), name));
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
                    .ok_or_else(|| UnreadableSmtp::Port(setting.clone()))
            })
            .transpose()?;
        let login = match (&self.mail_smtp_user, &self.mail_smtp_password) {
            (Some(user), Some(password)) => Some(SmtpLogin {
                user: user.value.trim().to_owned(),
                password: password.value.clone(),
            }),
            (None, None) => None,
            (Some(user), None) => return Err(UnreadableSmtp::NoPassword(user.source.clone())),
            (None, Some(password)) => return Err(UnreadableSmtp::NoUser(password.source.clone())),
        };

        Ok(Some(Smtp {
            from: from.value.trim().to_owned(),
            server: SmtpServer {
                host: name,
                port,
                security,
                login,
            },
            named_by: host.source.clone(),
        }))
    }
}

fn security(setting: &Setting) -> Result<Security, UnreadableSmtp> {
    match setting.value.trim().to_lowercase().as_str() {
        "tls" => Ok(Security::Tls),
        "starttls" => Ok(Security::StartTls),
        "plain" => Ok(Security::Plain),
        _ => Err(UnreadableSmtp::Security(setting.clone())),
    }
}

fn on_this_machine(host: &str) -> bool {
    matches!(
        host.to_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1" | "[::1]"
    )
}
