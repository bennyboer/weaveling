mod assets;
mod client_dir;
mod consumers;
mod file;
mod hosts;
mod limits;
mod listen;
mod log_format;
mod mail_limit;
mod metrics_listen;
mod passkey_sealing_key;
mod plain_http;
mod pool;
mod public_url;
mod secrets;
mod sending;
mod setting;
mod stretch;
#[cfg(test)]
mod tests;
mod totp_key;
mod transport;

use std::env;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::{
    Accounts, Backend, Flakiness, Mailing, Setting, SignUp, Unchosen, Unflaky, Unmailable,
    UnreadableAccounts, UnreadableSignUp, WEAVELING_ACCOUNTS, WEAVELING_DATA,
    WEAVELING_DATABASE_URL, WEAVELING_FLAKY, WEAVELING_MAIL_DROP, WEAVELING_MAIL_LOG,
    WEAVELING_SIGN_UP,
};
use file::BESIDE;

pub use assets::{
    UnfitSize, UnreadableAssets, WEAVELING_ASSETS_FOLDER, WEAVELING_ASSETS_MOST_EACH_ACCOUNT,
    WEAVELING_ASSETS_MOST_EACH_PROJECT, WEAVELING_ASSETS_MOST_EACH_UPLOAD,
    WEAVELING_ASSETS_MOST_KEPT,
};
pub use client_dir::WEAVELING_CLIENT_DIR;
pub use consumers::{
    UnreadableConsumers, UnreadableShare, WEAVELING_CONSUMERS_FOR_EACH_LISTENER,
    WEAVELING_LISTENERS_SHARE_OF_POOL, WEAVELING_MESSAGES_HANDLED_AT_ONCE,
};
pub use hosts::{UnreadableHosts, WEAVELING_HOSTS};
pub use limits::{
    UnreadableLimits, WEAVELING_LIMITS_EACH_IP_ADDRESS_MOST, WEAVELING_LIMITS_EACH_IP_ADDRESS_PER,
    WEAVELING_LIMITS_GIVING_FEEDBACK_MOST, WEAVELING_LIMITS_GIVING_FEEDBACK_PER,
    WEAVELING_LIMITS_INVITING_MOST, WEAVELING_LIMITS_INVITING_PER,
    WEAVELING_LIMITS_LARGEST_REQUEST, WEAVELING_LIMITS_MAKING_READING_COPIES_MOST,
    WEAVELING_LIMITS_MAKING_READING_COPIES_PER, WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT,
    WEAVELING_LIMITS_READING_COPIES_EACH_PROJECT, WEAVELING_LIMITS_SCENES_EACH_PROJECT,
    WEAVELING_LIMITS_STARTING_PROJECTS_MOST, WEAVELING_LIMITS_STARTING_PROJECTS_PER,
    WEAVELING_LIMITS_TRIES_ASKING_FOR_ADDRESS_LINKS, WEAVELING_LIMITS_TRIES_CHECKING_SECOND_FACTOR,
    WEAVELING_LIMITS_TRIES_CONFIRMING_PASSWORD, WEAVELING_LIMITS_TRIES_GUESSING_CODES,
    WEAVELING_LIMITS_TRIES_GUEST_PASSWORDS, WEAVELING_LIMITS_TRIES_INVITING_AN_ADDRESS,
    WEAVELING_LIMITS_TRIES_MAILING_JOINED_LINKS, WEAVELING_LIMITS_TRIES_MAILING_OWN_LINKS_AGAIN,
    WEAVELING_LIMITS_TRIES_SENDING_CODES, WEAVELING_LIMITS_TRIES_SIGNING_IN,
    WEAVELING_LIMITS_UPLOADING_MOST, WEAVELING_LIMITS_UPLOADING_PER,
};
pub use listen::{Unlistenable, WEAVELING_LISTEN};
pub use log_format::{LogFormat, UnreadableLogFormat, WEAVELING_LOG_FORMAT};
pub use mail_limit::{
    UnreadableMailLimit, UnreadableMailMost, UnreadableMailPer, UnreadableMailShares,
    WEAVELING_MAIL_MOST, WEAVELING_MAIL_PER, WEAVELING_MAIL_SHARES,
};
pub use metrics_listen::{UnlistenableMetrics, WEAVELING_METRICS_LISTEN};
pub use passkey_sealing_key::{
    UnreadablePasskeySealingKey, WEAVELING_PASSKEY_SEALING_KEY, WEAVELING_PASSKEY_SEALING_KEY_FILE,
};
pub use plain_http::{UnreadableSignInOverPlainHttp, WEAVELING_SIGN_IN_OVER_PLAIN_HTTP};
pub use pool::{POOL_PER_FEATURE, UnreadablePool, WEAVELING_POOL_PER_FEATURE};
pub use public_url::{UnreadablePublicUrl, WEAVELING_PUBLIC_URL};
pub use secrets::{UnsetSecrets, WEAVELING_ADDRESS_KEY, WEAVELING_ADDRESS_KEY_FILE};
pub use sending::{
    Sending, Through, UnreadableSending, WEAVELING_MAIL_FROM, WEAVELING_MAIL_RESEND_KEY,
    WEAVELING_MAIL_RESEND_KEY_FILE, WEAVELING_MAIL_SMTP_HOST, WEAVELING_MAIL_SMTP_PASSWORD,
    WEAVELING_MAIL_SMTP_PASSWORD_FILE, WEAVELING_MAIL_SMTP_PORT, WEAVELING_MAIL_SMTP_SECURITY,
    WEAVELING_MAIL_SMTP_USER,
};
pub use totp_key::{UnreadableTotpKey, WEAVELING_TOTP_KEY, WEAVELING_TOTP_KEY_FILE};
pub use transport::{
    Transport, UnreadableTransport, WEAVELING_NATS_MAX_BYTES, WEAVELING_NATS_ROOT,
    WEAVELING_NATS_URL, WEAVELING_TRANSPORT,
};

pub const WEAVELING_CONFIG: &str = "WEAVELING_CONFIG";

#[derive(Debug, Error)]
pub enum Unsettled {
    #[error("{0} names no settings file there is: {1}")]
    NoFile(String, PathBuf),
    #[error("the settings file {0} cannot be read: {1}")]
    Unreadable(PathBuf, String),
    #[error("{0} and {1} are both set; set one of them")]
    Doubled(String, String),
    #[error("{0} names the file {1}, which cannot be read: {2}")]
    SecretFile(String, PathBuf, String),
    #[error(transparent)]
    Backend(#[from] Unchosen),
    #[error(transparent)]
    Pool(#[from] UnreadablePool),
    #[error(transparent)]
    Accounts(#[from] UnreadableAccounts),
    #[error(transparent)]
    SignUp(#[from] UnreadableSignUp),
    #[error(transparent)]
    Flaky(#[from] Unflaky),
    #[error(transparent)]
    Listen(#[from] Unlistenable),
    #[error(transparent)]
    MetricsListen(#[from] UnlistenableMetrics),
    #[error(transparent)]
    LogFormat(#[from] UnreadableLogFormat),
    #[error(transparent)]
    PublicUrl(#[from] UnreadablePublicUrl),
    #[error(transparent)]
    Hosts(#[from] UnreadableHosts),
    #[error(transparent)]
    SignInOverPlainHttp(#[from] UnreadableSignInOverPlainHttp),
    #[error(transparent)]
    MailLimit(#[from] UnreadableMailLimit),
    #[error(transparent)]
    Limits(#[from] UnreadableLimits),
    #[error(transparent)]
    Assets(#[from] UnreadableAssets),
    #[error(transparent)]
    TotpKey(#[from] UnreadableTotpKey),
}

/// Every setting the server starts with, read once.
/// Built-in defaults come first, then a settings file, then the environment variables.
/// Later sources win.
#[derive(Debug, Default)]
pub struct Settings {
    listen: Option<Setting>,
    metrics_listen: Option<Setting>,
    log_format: Option<Setting>,
    public_url: Option<Setting>,
    hosts: Option<Setting>,
    sign_in_over_plain_http: Option<Setting>,
    client_dir: Option<Setting>,
    reload_port: Option<u16>,
    database_url: Option<Setting>,
    pool_per_feature: Option<Setting>,
    data: Option<Setting>,
    consumers_for_each_listener: Option<Setting>,
    messages_handled_at_once: Option<Setting>,
    listeners_share_of_pool: Option<Setting>,
    transport: Option<Setting>,
    nats_url: Option<Setting>,
    nats_root: Option<Setting>,
    nats_max_bytes: Option<Setting>,
    accounts: Option<Setting>,
    sign_up: Option<Setting>,
    mail_drop: Option<Setting>,
    mail_log: Option<Setting>,
    mail_most: Option<Setting>,
    mail_per: Option<Setting>,
    mail_shares: Option<Setting>,
    limits_largest_request: Option<Setting>,
    limits_projects_each_account: Option<Setting>,
    limits_starting_projects_most: Option<Setting>,
    limits_starting_projects_per: Option<Setting>,
    limits_making_reading_copies_most: Option<Setting>,
    limits_making_reading_copies_per: Option<Setting>,
    limits_uploading_most: Option<Setting>,
    limits_uploading_per: Option<Setting>,
    limits_giving_feedback_most: Option<Setting>,
    limits_giving_feedback_per: Option<Setting>,
    limits_inviting_most: Option<Setting>,
    limits_inviting_per: Option<Setting>,
    limits_scenes_each_project: Option<Setting>,
    limits_reading_copies_each_project: Option<Setting>,
    limits_each_ip_address_most: Option<Setting>,
    limits_each_ip_address_per: Option<Setting>,
    limits_tries_signing_in: Option<Setting>,
    limits_tries_sending_codes: Option<Setting>,
    limits_tries_checking_second_factor: Option<Setting>,
    limits_tries_confirming_password: Option<Setting>,
    limits_tries_guessing_codes: Option<Setting>,
    limits_tries_asking_for_address_links: Option<Setting>,
    limits_tries_inviting_an_address: Option<Setting>,
    limits_tries_guest_passwords: Option<Setting>,
    limits_tries_mailing_joined_links: Option<Setting>,
    limits_tries_mailing_own_links_again: Option<Setting>,
    mail_from: Option<Setting>,
    mail_smtp_host: Option<Setting>,
    mail_smtp_port: Option<Setting>,
    mail_smtp_security: Option<Setting>,
    mail_smtp_user: Option<Setting>,
    mail_smtp_password: Option<Setting>,
    mail_resend_key: Option<Setting>,
    flaky: Option<Setting>,
    assets_most_each_upload: Option<Setting>,
    assets_most_kept: Option<Setting>,
    assets_most_each_account: Option<Setting>,
    assets_most_each_project: Option<Setting>,
    assets_folder: Option<Setting>,
    totp_key: Option<Setting>,
    passkey_sealing_key: Option<Setting>,
    address_key: Option<Setting>,
}

impl Settings {
    /// The settings this process was started with.
    /// They come from its arguments and environment variables, and from the settings file they name or the one next to it.
    pub fn of_this_process() -> Result<Self, Unsettled> {
        Self::read(
            env::args().skip(1),
            |name| env::var(name).ok(),
            Path::new("."),
        )
    }

    pub fn read(
        arguments: impl IntoIterator<Item = String>,
        variable: impl Fn(&str) -> Option<String>,
        beside: &Path,
    ) -> Result<Self, Unsettled> {
        let mut settings = match file::named(arguments, &variable) {
            Some((named_by, path)) => {
                if !path.is_file() {
                    return Err(Unsettled::NoFile(named_by, path));
                }

                Self::filed(&path)?
            }
            None => {
                let beside = beside.join(BESIDE);
                if beside.is_file() {
                    Self::filed(&beside)?
                } else {
                    Self::default()
                }
            }
        };
        settings.set_by_variables(&variable)?;

        Ok(settings)
    }

    pub fn backend(&self) -> Result<Backend, Unsettled> {
        Ok(Backend::chosen(
            self.database_url.clone(),
            self.data.clone(),
            self.pool_per_feature()?,
        )?)
    }

    pub fn accounts(&self) -> Result<Accounts, UnreadableAccounts> {
        Accounts::chosen(self.accounts.clone())
    }

    pub fn sign_up(&self) -> Result<SignUp, UnreadableSignUp> {
        SignUp::chosen(self.sign_up.clone())
    }

    pub fn mailing(&self) -> Result<Mailing, Unmailable> {
        Mailing::chosen(
            self.mail_drop.clone(),
            self.mail_log.clone(),
            self.sending()?,
        )
    }

    pub fn flakiness(&self) -> Result<Option<Flakiness>, Unflaky> {
        self.flaky.clone().map(Flakiness::parse).transpose()
    }

    fn set_by_variables(
        &mut self,
        variable: &impl Fn(&str) -> Option<String>,
    ) -> Result<(), Unsettled> {
        let set = |name: &str| {
            variable(name)
                .filter(|value| !value.trim().is_empty())
                .map(|value| Setting::new(name, value))
        };

        for (name, setting) in [
            (WEAVELING_LISTEN, &mut self.listen),
            (WEAVELING_METRICS_LISTEN, &mut self.metrics_listen),
            (WEAVELING_LOG_FORMAT, &mut self.log_format),
            (WEAVELING_PUBLIC_URL, &mut self.public_url),
            (WEAVELING_HOSTS, &mut self.hosts),
            (
                WEAVELING_SIGN_IN_OVER_PLAIN_HTTP,
                &mut self.sign_in_over_plain_http,
            ),
            (WEAVELING_CLIENT_DIR, &mut self.client_dir),
            (WEAVELING_DATABASE_URL, &mut self.database_url),
            (WEAVELING_POOL_PER_FEATURE, &mut self.pool_per_feature),
            (WEAVELING_DATA, &mut self.data),
            (
                WEAVELING_CONSUMERS_FOR_EACH_LISTENER,
                &mut self.consumers_for_each_listener,
            ),
            (
                WEAVELING_MESSAGES_HANDLED_AT_ONCE,
                &mut self.messages_handled_at_once,
            ),
            (
                WEAVELING_LISTENERS_SHARE_OF_POOL,
                &mut self.listeners_share_of_pool,
            ),
            (WEAVELING_TRANSPORT, &mut self.transport),
            (WEAVELING_NATS_URL, &mut self.nats_url),
            (WEAVELING_NATS_ROOT, &mut self.nats_root),
            (WEAVELING_NATS_MAX_BYTES, &mut self.nats_max_bytes),
            (WEAVELING_ACCOUNTS, &mut self.accounts),
            (WEAVELING_SIGN_UP, &mut self.sign_up),
            (WEAVELING_MAIL_DROP, &mut self.mail_drop),
            (WEAVELING_MAIL_LOG, &mut self.mail_log),
            (WEAVELING_MAIL_MOST, &mut self.mail_most),
            (WEAVELING_MAIL_PER, &mut self.mail_per),
            (WEAVELING_MAIL_SHARES, &mut self.mail_shares),
            (
                WEAVELING_LIMITS_LARGEST_REQUEST,
                &mut self.limits_largest_request,
            ),
            (
                WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT,
                &mut self.limits_projects_each_account,
            ),
            (
                WEAVELING_LIMITS_STARTING_PROJECTS_MOST,
                &mut self.limits_starting_projects_most,
            ),
            (
                WEAVELING_LIMITS_STARTING_PROJECTS_PER,
                &mut self.limits_starting_projects_per,
            ),
            (
                WEAVELING_LIMITS_MAKING_READING_COPIES_MOST,
                &mut self.limits_making_reading_copies_most,
            ),
            (
                WEAVELING_LIMITS_MAKING_READING_COPIES_PER,
                &mut self.limits_making_reading_copies_per,
            ),
            (
                WEAVELING_LIMITS_UPLOADING_MOST,
                &mut self.limits_uploading_most,
            ),
            (
                WEAVELING_LIMITS_UPLOADING_PER,
                &mut self.limits_uploading_per,
            ),
            (
                WEAVELING_LIMITS_GIVING_FEEDBACK_MOST,
                &mut self.limits_giving_feedback_most,
            ),
            (
                WEAVELING_LIMITS_GIVING_FEEDBACK_PER,
                &mut self.limits_giving_feedback_per,
            ),
            (
                WEAVELING_LIMITS_INVITING_MOST,
                &mut self.limits_inviting_most,
            ),
            (WEAVELING_LIMITS_INVITING_PER, &mut self.limits_inviting_per),
            (
                WEAVELING_LIMITS_SCENES_EACH_PROJECT,
                &mut self.limits_scenes_each_project,
            ),
            (
                WEAVELING_LIMITS_READING_COPIES_EACH_PROJECT,
                &mut self.limits_reading_copies_each_project,
            ),
            (
                WEAVELING_LIMITS_EACH_IP_ADDRESS_MOST,
                &mut self.limits_each_ip_address_most,
            ),
            (
                WEAVELING_LIMITS_EACH_IP_ADDRESS_PER,
                &mut self.limits_each_ip_address_per,
            ),
            (
                WEAVELING_LIMITS_TRIES_SIGNING_IN,
                &mut self.limits_tries_signing_in,
            ),
            (
                WEAVELING_LIMITS_TRIES_SENDING_CODES,
                &mut self.limits_tries_sending_codes,
            ),
            (
                WEAVELING_LIMITS_TRIES_CHECKING_SECOND_FACTOR,
                &mut self.limits_tries_checking_second_factor,
            ),
            (
                WEAVELING_LIMITS_TRIES_CONFIRMING_PASSWORD,
                &mut self.limits_tries_confirming_password,
            ),
            (
                WEAVELING_LIMITS_TRIES_GUESSING_CODES,
                &mut self.limits_tries_guessing_codes,
            ),
            (
                WEAVELING_LIMITS_TRIES_ASKING_FOR_ADDRESS_LINKS,
                &mut self.limits_tries_asking_for_address_links,
            ),
            (
                WEAVELING_LIMITS_TRIES_INVITING_AN_ADDRESS,
                &mut self.limits_tries_inviting_an_address,
            ),
            (
                WEAVELING_LIMITS_TRIES_GUEST_PASSWORDS,
                &mut self.limits_tries_guest_passwords,
            ),
            (
                WEAVELING_LIMITS_TRIES_MAILING_JOINED_LINKS,
                &mut self.limits_tries_mailing_joined_links,
            ),
            (
                WEAVELING_LIMITS_TRIES_MAILING_OWN_LINKS_AGAIN,
                &mut self.limits_tries_mailing_own_links_again,
            ),
            (WEAVELING_MAIL_FROM, &mut self.mail_from),
            (WEAVELING_MAIL_SMTP_HOST, &mut self.mail_smtp_host),
            (WEAVELING_MAIL_SMTP_PORT, &mut self.mail_smtp_port),
            (WEAVELING_MAIL_SMTP_SECURITY, &mut self.mail_smtp_security),
            (WEAVELING_MAIL_SMTP_USER, &mut self.mail_smtp_user),
            (WEAVELING_FLAKY, &mut self.flaky),
            (
                WEAVELING_ASSETS_MOST_EACH_UPLOAD,
                &mut self.assets_most_each_upload,
            ),
            (WEAVELING_ASSETS_MOST_KEPT, &mut self.assets_most_kept),
            (
                WEAVELING_ASSETS_MOST_EACH_ACCOUNT,
                &mut self.assets_most_each_account,
            ),
            (
                WEAVELING_ASSETS_MOST_EACH_PROJECT,
                &mut self.assets_most_each_project,
            ),
            (WEAVELING_ASSETS_FOLDER, &mut self.assets_folder),
        ] {
            if let Some(given) = set(name) {
                *setting = Some(given);
            }
        }
        if self.client_dir.is_none() {
            self.client_dir = set(client_dir::LEPTOS_SITE_ROOT);
        }
        if variable(client_dir::LEPTOS_WATCH).as_deref() == Some("true") {
            self.reload_port =
                variable(client_dir::LEPTOS_RELOAD_PORT).and_then(|port| port.trim().parse().ok());
        }
        if let Some(totp_key) =
            setting::secret(set(WEAVELING_TOTP_KEY), set(WEAVELING_TOTP_KEY_FILE))?
        {
            self.totp_key = Some(totp_key);
        }
        if let Some(sealing_key) = setting::secret(
            set(WEAVELING_PASSKEY_SEALING_KEY),
            set(WEAVELING_PASSKEY_SEALING_KEY_FILE),
        )? {
            self.passkey_sealing_key = Some(sealing_key);
        }
        if let Some(address_key) =
            setting::secret(set(WEAVELING_ADDRESS_KEY), set(WEAVELING_ADDRESS_KEY_FILE))?
        {
            self.address_key = Some(address_key);
        }
        if let Some(password) = setting::secret(
            set(WEAVELING_MAIL_SMTP_PASSWORD),
            set(WEAVELING_MAIL_SMTP_PASSWORD_FILE),
        )? {
            self.mail_smtp_password = Some(password);
        }
        if let Some(key) = setting::secret(
            set(WEAVELING_MAIL_RESEND_KEY),
            set(WEAVELING_MAIL_RESEND_KEY_FILE),
        )? {
            self.mail_resend_key = Some(key);
        }

        Ok(())
    }
}
