use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Setting, Settings, Unsettled, WEAVELING_CONFIG, setting};

pub(super) const BESIDE: &str = "weaveling.toml";
const CONFIG_FLAG: &str = "--config";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Filed {
    server: FiledServer,
    storage: FiledStorage,
    accounts: FiledAccounts,
    mail: FiledMail,
    limits: FiledLimits,
    assets: FiledAssets,
    secrets: FiledSecrets,
    messaging: FiledMessaging,
    metrics: FiledMetrics,
    log: FiledLog,
    testing: FiledTesting,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledServer {
    listen: Option<toml::Value>,
    public_url: Option<toml::Value>,
    hosts: Option<toml::Value>,
    sign_in_over_plain_http: Option<toml::Value>,
    client_dir: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledStorage {
    database_url: Option<toml::Value>,
    pool_per_feature: Option<toml::Value>,
    data: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledAccounts {
    enabled: Option<toml::Value>,
    sign_up: Option<toml::Value>,
    totp_key: Option<toml::Value>,
    totp_key_file: Option<toml::Value>,
    passkey_sealing_key: Option<toml::Value>,
    passkey_sealing_key_file: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledMail {
    drop: Option<toml::Value>,
    log: Option<toml::Value>,
    most: Option<toml::Value>,
    per: Option<toml::Value>,
    shares: Option<toml::Value>,
    from: Option<toml::Value>,
    smtp_host: Option<toml::Value>,
    smtp_port: Option<toml::Value>,
    smtp_security: Option<toml::Value>,
    smtp_user: Option<toml::Value>,
    smtp_password: Option<toml::Value>,
    smtp_password_file: Option<toml::Value>,
    resend_key: Option<toml::Value>,
    resend_key_file: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledLimits {
    largest_request: Option<toml::Value>,
    projects_each_account: Option<toml::Value>,
    starting_projects: FiledRateLimit,
    making_reading_copies: FiledRateLimit,
    uploading: FiledRateLimit,
    giving_feedback: FiledRateLimit,
    inviting: FiledRateLimit,
    scenes_each_project: Option<toml::Value>,
    reading_copies_each_project: Option<toml::Value>,
    each_ip_address: FiledRateLimit,
    tries: FiledTries,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledTries {
    signing_in: Option<toml::Value>,
    sending_codes: Option<toml::Value>,
    checking_second_factor: Option<toml::Value>,
    confirming_password: Option<toml::Value>,
    guessing_codes: Option<toml::Value>,
    asking_for_address_links: Option<toml::Value>,
    inviting_an_address: Option<toml::Value>,
    guest_passwords: Option<toml::Value>,
    mailing_joined_links: Option<toml::Value>,
    mailing_own_links_again: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledRateLimit {
    most: Option<toml::Value>,
    per: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledAssets {
    most_each_upload: Option<toml::Value>,
    most_kept: Option<toml::Value>,
    most_each_account: Option<toml::Value>,
    most_each_project: Option<toml::Value>,
    folder: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledSecrets {
    address_key: Option<toml::Value>,
    address_key_file: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledMessaging {
    consumers_for_each_listener: Option<toml::Value>,
    handled_at_once: Option<toml::Value>,
    listeners_share_of_pool: Option<toml::Value>,
    transport: Option<toml::Value>,
    nats_url: Option<toml::Value>,
    nats_root: Option<toml::Value>,
    nats_max_bytes: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledMetrics {
    listen: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledLog {
    format: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FiledTesting {
    flaky: Option<toml::Value>,
}

impl Settings {
    pub(super) fn filed(path: &Path) -> Result<Self, Unsettled> {
        let written = fs::read_to_string(path)
            .map_err(|why| Unsettled::Unreadable(path.to_owned(), why.to_string()))?;
        let filed: Filed = toml::from_str(&written)
            .map_err(|why| Unsettled::Unreadable(path.to_owned(), why.to_string()))?;
        let key = |name: &str| format!("{name} in {}", path.display());

        Ok(Self {
            listen: setting(key("server.listen"), filed.server.listen),
            metrics_listen: setting(key("metrics.listen"), filed.metrics.listen),
            log_format: setting(key("log.format"), filed.log.format),
            public_url: setting(key("server.public_url"), filed.server.public_url),
            hosts: setting(key("server.hosts"), filed.server.hosts),
            sign_in_over_plain_http: setting(
                key("server.sign_in_over_plain_http"),
                filed.server.sign_in_over_plain_http,
            ),
            client_dir: setting(key("server.client_dir"), filed.server.client_dir),
            reload_port: None,
            database_url: setting(key("storage.database_url"), filed.storage.database_url),
            pool_per_feature: setting(
                key("storage.pool_per_feature"),
                filed.storage.pool_per_feature,
            ),
            data: setting(key("storage.data"), filed.storage.data),
            consumers_for_each_listener: setting(
                key("messaging.consumers_for_each_listener"),
                filed.messaging.consumers_for_each_listener,
            ),
            messages_handled_at_once: setting(
                key("messaging.handled_at_once"),
                filed.messaging.handled_at_once,
            ),
            listeners_share_of_pool: setting(
                key("messaging.listeners_share_of_pool"),
                filed.messaging.listeners_share_of_pool,
            ),
            transport: setting(key("messaging.transport"), filed.messaging.transport),
            nats_url: setting(key("messaging.nats_url"), filed.messaging.nats_url),
            nats_root: setting(key("messaging.nats_root"), filed.messaging.nats_root),
            nats_max_bytes: setting(
                key("messaging.nats_max_bytes"),
                filed.messaging.nats_max_bytes,
            ),
            accounts: setting(key("accounts.enabled"), filed.accounts.enabled),
            sign_up: setting(key("accounts.sign_up"), filed.accounts.sign_up),
            mail_drop: setting(key("mail.drop"), filed.mail.drop),
            mail_log: setting(key("mail.log"), filed.mail.log),
            mail_most: setting(key("mail.most"), filed.mail.most),
            mail_per: setting(key("mail.per"), filed.mail.per),
            mail_shares: setting(key("mail.shares"), filed.mail.shares),
            limits_largest_request: setting(
                key("limits.largest_request"),
                filed.limits.largest_request,
            ),
            limits_projects_each_account: setting(
                key("limits.projects_each_account"),
                filed.limits.projects_each_account,
            ),
            limits_starting_projects_most: setting(
                key("limits.starting_projects.most"),
                filed.limits.starting_projects.most,
            ),
            limits_starting_projects_per: setting(
                key("limits.starting_projects.per"),
                filed.limits.starting_projects.per,
            ),
            limits_making_reading_copies_most: setting(
                key("limits.making_reading_copies.most"),
                filed.limits.making_reading_copies.most,
            ),
            limits_making_reading_copies_per: setting(
                key("limits.making_reading_copies.per"),
                filed.limits.making_reading_copies.per,
            ),
            limits_uploading_most: setting(
                key("limits.uploading.most"),
                filed.limits.uploading.most,
            ),
            limits_uploading_per: setting(key("limits.uploading.per"), filed.limits.uploading.per),
            limits_giving_feedback_most: setting(
                key("limits.giving_feedback.most"),
                filed.limits.giving_feedback.most,
            ),
            limits_giving_feedback_per: setting(
                key("limits.giving_feedback.per"),
                filed.limits.giving_feedback.per,
            ),
            limits_inviting_most: setting(key("limits.inviting.most"), filed.limits.inviting.most),
            limits_inviting_per: setting(key("limits.inviting.per"), filed.limits.inviting.per),
            limits_scenes_each_project: setting(
                key("limits.scenes_each_project"),
                filed.limits.scenes_each_project,
            ),
            limits_reading_copies_each_project: setting(
                key("limits.reading_copies_each_project"),
                filed.limits.reading_copies_each_project,
            ),
            limits_each_ip_address_most: setting(
                key("limits.each_ip_address.most"),
                filed.limits.each_ip_address.most,
            ),
            limits_each_ip_address_per: setting(
                key("limits.each_ip_address.per"),
                filed.limits.each_ip_address.per,
            ),
            limits_tries_signing_in: setting(
                key("limits.tries.signing_in"),
                filed.limits.tries.signing_in,
            ),
            limits_tries_sending_codes: setting(
                key("limits.tries.sending_codes"),
                filed.limits.tries.sending_codes,
            ),
            limits_tries_checking_second_factor: setting(
                key("limits.tries.checking_second_factor"),
                filed.limits.tries.checking_second_factor,
            ),
            limits_tries_confirming_password: setting(
                key("limits.tries.confirming_password"),
                filed.limits.tries.confirming_password,
            ),
            limits_tries_guessing_codes: setting(
                key("limits.tries.guessing_codes"),
                filed.limits.tries.guessing_codes,
            ),
            limits_tries_asking_for_address_links: setting(
                key("limits.tries.asking_for_address_links"),
                filed.limits.tries.asking_for_address_links,
            ),
            limits_tries_inviting_an_address: setting(
                key("limits.tries.inviting_an_address"),
                filed.limits.tries.inviting_an_address,
            ),
            limits_tries_guest_passwords: setting(
                key("limits.tries.guest_passwords"),
                filed.limits.tries.guest_passwords,
            ),
            limits_tries_mailing_joined_links: setting(
                key("limits.tries.mailing_joined_links"),
                filed.limits.tries.mailing_joined_links,
            ),
            limits_tries_mailing_own_links_again: setting(
                key("limits.tries.mailing_own_links_again"),
                filed.limits.tries.mailing_own_links_again,
            ),
            mail_from: setting(key("mail.from"), filed.mail.from),
            mail_smtp_host: setting(key("mail.smtp_host"), filed.mail.smtp_host),
            mail_smtp_port: setting(key("mail.smtp_port"), filed.mail.smtp_port),
            mail_smtp_security: setting(key("mail.smtp_security"), filed.mail.smtp_security),
            mail_smtp_user: setting(key("mail.smtp_user"), filed.mail.smtp_user),
            mail_smtp_password: setting::secret(
                setting(key("mail.smtp_password"), filed.mail.smtp_password),
                setting(
                    key("mail.smtp_password_file"),
                    filed.mail.smtp_password_file,
                ),
            )?,
            mail_resend_key: setting::secret(
                setting(key("mail.resend_key"), filed.mail.resend_key),
                setting(key("mail.resend_key_file"), filed.mail.resend_key_file),
            )?,
            flaky: setting(key("testing.flaky"), filed.testing.flaky),
            assets_most_each_upload: setting(
                key("assets.most_each_upload"),
                filed.assets.most_each_upload,
            ),
            assets_most_kept: setting(key("assets.most_kept"), filed.assets.most_kept),
            assets_most_each_account: setting(
                key("assets.most_each_account"),
                filed.assets.most_each_account,
            ),
            assets_most_each_project: setting(
                key("assets.most_each_project"),
                filed.assets.most_each_project,
            ),
            assets_folder: setting(key("assets.folder"), filed.assets.folder),
            totp_key: setting::secret(
                setting(key("accounts.totp_key"), filed.accounts.totp_key),
                setting(key("accounts.totp_key_file"), filed.accounts.totp_key_file),
            )?,
            passkey_sealing_key: setting::secret(
                setting(
                    key("accounts.passkey_sealing_key"),
                    filed.accounts.passkey_sealing_key,
                ),
                setting(
                    key("accounts.passkey_sealing_key_file"),
                    filed.accounts.passkey_sealing_key_file,
                ),
            )?,
            address_key: setting::secret(
                setting(key("secrets.address_key"), filed.secrets.address_key),
                setting(
                    key("secrets.address_key_file"),
                    filed.secrets.address_key_file,
                ),
            )?,
        })
    }
}

pub(super) fn named(
    arguments: impl IntoIterator<Item = String>,
    variable: &impl Fn(&str) -> Option<String>,
) -> Option<(String, PathBuf)> {
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == CONFIG_FLAG {
            return arguments
                .next()
                .map(|path| (CONFIG_FLAG.to_owned(), PathBuf::from(path)));
        }
        if let Some(path) = argument.strip_prefix("--config=") {
            return Some((CONFIG_FLAG.to_owned(), PathBuf::from(path)));
        }
    }

    variable(WEAVELING_CONFIG)
        .filter(|path| !path.trim().is_empty())
        .map(|path| (WEAVELING_CONFIG.to_owned(), PathBuf::from(path)))
}

fn setting(source: String, value: Option<toml::Value>) -> Option<Setting> {
    let value = match value? {
        toml::Value::String(written) => written,
        toml::Value::Boolean(true) => "on".to_owned(),
        toml::Value::Boolean(false) => "off".to_owned(),
        toml::Value::Array(listed) => listed
            .iter()
            .map(|each| match each {
                toml::Value::String(written) => written.clone(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    };

    (!value.trim().is_empty()).then(|| Setting::new(source, value))
}
