use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use assets_wiring::Limits;
use units::UnreadableSize;

use super::*;
use ::limits::{RateLimit, Share, SharedRateLimit, TriesLimit};

use crate::{AssetSettings, InstanceLimits, InstanceTries, MailLimit};

static FOLDERS: AtomicUsize = AtomicUsize::new(0);

fn a_folder() -> PathBuf {
    let folder = env::temp_dir().join(format!(
        "weaveling-settings-{}-{}",
        std::process::id(),
        FOLDERS.fetch_add(1, Ordering::Relaxed)
    ));
    let _gone = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder can be made");

    folder
}

fn a_file(folder: &Path, named: &str, written: &str) -> PathBuf {
    let path = folder.join(named);
    fs::write(&path, written).expect("a file can be written");

    path
}

fn variables(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let set: HashMap<String, String> = set
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();

    move |name| set.get(name).cloned()
}

fn no_arguments() -> Vec<String> {
    Vec::new()
}

#[test]
fn with_neither_a_file_nor_variables_everything_is_as_built_in() {
    // given: no settings file and no variables
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: the work is kept in memory, without accounts, anyone may sign up, mails go nowhere
    assert_eq!(settings.backend().expect("built in"), Backend::InMemory);
    assert_eq!(settings.accounts().expect("built in"), Accounts::Off);
    assert_eq!(settings.sign_up().expect("built in"), SignUp::Open);
    assert_eq!(settings.mailing(), Ok(Mailing::Nowhere));
    // and: nothing is refused on purpose
    assert!(settings.flakiness().expect("built in").is_none());
}

#[test]
fn a_file_beside_the_server_is_read_by_itself() {
    // given: a settings file beside the server
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[storage]\ndata = \"/srv/weaveling\"\n\n[accounts]\nenabled = true\nsign_up = \"invitation\"\n",
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("a file beside is read");

    // then: what it says holds
    assert_eq!(
        settings.backend().expect("one place"),
        Backend::Sqlite {
            directory: "/srv/weaveling".into()
        }
    );
    assert_eq!(settings.accounts().expect("on"), Accounts::On);
    assert_eq!(
        settings.sign_up().expect("by invitation"),
        SignUp::ByInvitation
    );
}

#[test]
fn a_variable_wins_over_the_file() {
    // given: a settings file keeping the work in a folder
    let folder = a_folder();
    a_file(&folder, BESIDE, "[storage]\ndata = \"/srv/weaveling\"\n");

    // when: the settings are read with a variable naming another
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_DATA, "/elsewhere")]),
        &folder,
    )
    .expect("all are read");

    // then: the variable's holds
    assert_eq!(
        settings.backend().expect("one place"),
        Backend::Sqlite {
            directory: "/elsewhere".into()
        }
    );
}

#[test]
fn a_blank_variable_leaves_the_value_of_the_file() {
    // given: a settings file turning accounts on
    let folder = a_folder();
    a_file(&folder, BESIDE, "[accounts]\nenabled = \"on\"\n");

    // when: the settings are read with the variable set but blank
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_ACCOUNTS, "  ")]),
        &folder,
    )
    .expect("all are read");

    // then: the file's holds
    assert_eq!(settings.accounts().expect("on"), Accounts::On);
}

#[test]
fn a_file_named_by_flag_or_variable_is_read_in_place_of_the_one_beside() {
    // given: a file beside the server, and two others
    let folder = a_folder();
    a_file(&folder, BESIDE, "[accounts]\nsign_up = \"open\"\n");
    let flagged = a_file(
        &folder,
        "flagged.toml",
        "[accounts]\nsign_up = \"invitation\"\n",
    );
    let named = a_file(&folder, "named.toml", "[mail]\ndrop = \"/mails\"\n");

    // when: one is named by the flag and the other by the variable
    let settings = Settings::read(
        ["--config".to_owned(), flagged.display().to_string()],
        variables(&[(WEAVELING_CONFIG, &named.display().to_string())]),
        &folder,
    )
    .expect("the flagged file is read");

    // then: the flag's file holds
    assert_eq!(
        settings.sign_up().expect("by invitation"),
        SignUp::ByInvitation
    );
    // and: the variable's file is not read
    assert_eq!(settings.mailing(), Ok(Mailing::Nowhere));
    // when: only the variable names one
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_CONFIG, &named.display().to_string())]),
        &folder,
    )
    .expect("the named file is read");
    // then: its holds, and not the one beside
    assert_eq!(
        settings.mailing(),
        Ok(Mailing::Dropped {
            into: "/mails".into()
        })
    );
}

#[test]
fn a_file_named_that_is_not_there_stops_the_start() {
    // given: no file where the flag points
    let folder = a_folder();

    // when: the settings are read
    let refused = Settings::read(
        ["--config=missing.toml".to_owned()],
        variables(&[]),
        &folder,
    );

    // then: it is refused, naming who named it
    assert!(
        matches!(&refused, Err(Unsettled::NoFile(by, _)) if by == "--config"),
        "a file asked for and missing is a mistake to be told, not a reason to start on defaults: {refused:?}"
    );
}

#[test]
fn a_key_the_file_does_not_know_stops_the_start() {
    // given: a settings file with a misspelt key
    let folder = a_folder();
    a_file(&folder, BESIDE, "[accounts]\nenabeld = true\n");

    // when: the settings are read
    let refused = Settings::read(no_arguments(), variables(&[]), &folder);

    // then: it is refused, naming the file
    assert!(
        matches!(&refused, Err(Unsettled::Unreadable(path, why)) if path.ends_with(BESIDE) && why.contains("enabeld")),
        "a misspelt key read as missing would leave the setting at its default without a word: {refused:?}"
    );
}

#[test]
fn a_value_that_cannot_be_read_says_where_it_was_written() {
    // given: a settings file with a word accounts do not know
    let folder = a_folder();
    a_file(&folder, BESIDE, "[accounts]\nenabled = \"maybe\"\n");

    // when: the settings are read and accounts asked for
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file itself is read");
    let refused = settings.accounts();

    // then: the refusal names the key and the file
    let refusal = refused
        .expect_err("maybe is neither on nor off")
        .to_string();
    assert!(
        refusal.contains("accounts.enabled in") && refusal.contains(BESIDE),
        "{refusal}"
    );
}

#[test]
fn the_server_listens_where_it_is_set_and_at_its_usual_place_otherwise() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: it listens on this machine only, at port 3000
    assert_eq!(
        settings.listen().expect("built in"),
        "127.0.0.1:3000".parse().expect("an address")
    );
    // when: a file and a variable each name a place
    a_file(
        &folder,
        BESIDE,
        "[server]
listen = \"0.0.0.0:8000\"
",
    );
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_LISTEN, "[::1]:9000")]),
        &folder,
    )
    .expect("all are read");
    // then: the variable's holds
    assert_eq!(
        settings.listen().expect("an address"),
        "[::1]:9000".parse().expect("an address")
    );
}

#[test]
fn a_place_to_listen_that_is_no_address_and_port_says_where_it_was_written() {
    // given: a settings file naming a port without an address
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[server]
listen = \"3000\"
",
    );

    // when: where to listen is asked
    let refused = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("the file itself is read")
        .listen();

    // then: it is refused, naming the key and what would do
    let refusal = refused.expect_err("a port alone is no place").to_string();
    assert!(
        refusal.contains("server.listen in") && refusal.contains("127.0.0.1:3000"),
        "{refusal}"
    );
}

#[test]
fn logs_are_text_unless_json_is_chosen() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: the logs are text
    assert_eq!(settings.log_format(), Ok(LogFormat::Text));
    // when: a file chooses JSON, and a variable text over it
    a_file(
        &folder,
        BESIDE,
        "[log]
format = \"JSON\"
",
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    let both = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_LOG_FORMAT, "text")]),
        &folder,
    )
    .expect("all are read");
    // then: the file's holds alone, whatever its case, and the variable's over it
    assert_eq!(filed.log_format(), Ok(LogFormat::Json));
    assert_eq!(both.log_format(), Ok(LogFormat::Text));
}

#[test]
fn a_log_format_neither_text_nor_json_says_where_it_was_written() {
    // given: a settings file naming a format nobody knows
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[log]
format = \"yaml\"
",
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the format is refused, naming where it was written and what is known
    let refused = settings
        .log_format()
        .expect_err("yaml is no format logs are written in");
    let told = refused.to_string();
    assert!(told.contains("log.format in"), "{told}");
    assert!(told.contains("'text' or 'json'"), "{told}");
}

#[test]
fn metrics_are_served_only_where_a_place_is_set() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: no metrics are served
    assert_eq!(settings.metrics_listen(), Ok(None));
    // when: a file and a variable each name a place
    a_file(
        &folder,
        BESIDE,
        "[metrics]
listen = \"0.0.0.0:9300\"
",
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    let both = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_METRICS_LISTEN, "127.0.0.1:9400")]),
        &folder,
    )
    .expect("all are read");
    // then: the file's holds alone, and the variable's over it
    assert_eq!(
        filed.metrics_listen(),
        Ok(Some("0.0.0.0:9300".parse().expect("an address")))
    );
    assert_eq!(
        both.metrics_listen(),
        Ok(Some("127.0.0.1:9400".parse().expect("an address")))
    );
}

#[test]
fn a_place_for_the_metrics_that_is_no_address_and_port_says_where_it_was_written() {
    // given: a settings file naming a port without an address
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[metrics]
listen = \"9300\"
",
    );

    // when: where to serve the metrics is asked
    let refused = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("the file itself is read")
        .metrics_listen();

    // then: it is refused, naming the key and what would do
    let refusal = refused.expect_err("a port alone is no place").to_string();
    assert!(
        refusal.contains("metrics.listen in") && refusal.contains("0.0.0.0:9300"),
        "{refusal}"
    );
}

#[test]
fn each_listener_has_one_consumer_unless_told_otherwise() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: each listener has one consumer
    assert_eq!(settings.consumers_for_each_listener(), Ok(1));
    // when: a file asks for three
    a_file(
        &folder,
        BESIDE,
        "[messaging]\nconsumers_for_each_listener = 3\n",
    );
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    // then: each has three
    assert_eq!(settings.consumers_for_each_listener(), Ok(3));
}

#[test]
fn listeners_use_half_of_each_pool_unless_told_otherwise() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: listeners use half of each pool
    assert_eq!(settings.listeners_share_of_pool(), Ok(50));
    // when: a file asks for a fifth and a variable for all of it
    a_file(
        &folder,
        BESIDE,
        "[messaging]\nlisteners_share_of_pool = 20\n",
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    let varied = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_LISTENERS_SHARE_OF_POOL, "100")]),
        &folder,
    )
    .expect("all are read");
    // then: the file's fifth holds where no variable says otherwise
    assert_eq!(filed.listeners_share_of_pool(), Ok(20));
    // and: the variable's whole pool holds over the file
    assert_eq!(varied.listeners_share_of_pool(), Ok(100));
    // and: none and more than all are refused, naming the variable
    for unusable in ["0", "101", "half"] {
        let refusal = Settings::read(
            no_arguments(),
            variables(&[(WEAVELING_LISTENERS_SHARE_OF_POOL, unusable)]),
            &folder,
        )
        .expect("all are read")
        .listeners_share_of_pool()
        .expect_err("a share must be from 1 to 100")
        .to_string();
        assert!(
            refusal.contains(WEAVELING_LISTENERS_SHARE_OF_POOL) && refusal.contains("such as 50"),
            "{unusable}: {refusal}"
        );
    }
}

#[test]
fn sixteen_messages_are_handled_at_once_unless_told_otherwise() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: sixteen messages are handled at once
    assert_eq!(settings.messages_handled_at_once(), Ok(16));
    // when: a file asks for four and a variable for none
    a_file(&folder, BESIDE, "[messaging]\nhandled_at_once = 4\n");
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    let refused = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_MESSAGES_HANDLED_AT_ONCE, "0")]),
        &folder,
    )
    .expect("all are read")
    .messages_handled_at_once();
    // then: the file's four holds
    assert_eq!(settings.messages_handled_at_once(), Ok(4));
    // and: none is refused, naming the variable
    let refusal = refused
        .expect_err("handling none hears nothing")
        .to_string();
    assert!(
        refusal.contains(WEAVELING_MESSAGES_HANDLED_AT_ONCE) && refusal.contains("such as 16"),
        "{refusal}"
    );
}

#[test]
fn consumers_for_each_listener_fewer_than_one_say_where_they_were_written() {
    // given: a variable asking for none
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_CONSUMERS_FOR_EACH_LISTENER, "0")]),
        &folder,
    )
    .expect("the variable itself is read");

    // when: how many consumers each listener has is asked
    let refused = settings.consumers_for_each_listener();

    // then: it is refused, naming the variable and what would do
    let refusal = refused
        .expect_err("a listener without a consumer hears nothing")
        .to_string();
    assert!(
        refusal.contains(WEAVELING_CONSUMERS_FOR_EACH_LISTENER) && refusal.contains("at least 1"),
        "{refusal}"
    );
}

#[test]
fn sign_in_over_plain_http_is_off_unless_turned_on() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: sign-in over plain http is off
    assert_eq!(settings.sign_in_over_plain_http(), Ok(false));
    // when: a file turns it on
    a_file(
        &folder,
        BESIDE,
        "[server]\nsign_in_over_plain_http = true\n",
    );
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");
    // then: it is on
    assert_eq!(settings.sign_in_over_plain_http(), Ok(true));
    // when: a variable turns it off again
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_SIGN_IN_OVER_PLAIN_HTTP, "off")]),
        &folder,
    )
    .expect("all are read");
    // then: the variable's holds
    assert_eq!(settings.sign_in_over_plain_http(), Ok(false));
}

#[test]
fn sign_in_over_plain_http_neither_on_nor_off_says_where_it_was_written() {
    // given: a variable that is neither on nor off
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_SIGN_IN_OVER_PLAIN_HTTP, "yes")]),
        &folder,
    )
    .expect("the variable itself is read");

    // when: whether sign-in over plain http is on is asked
    let refused = settings.sign_in_over_plain_http();

    // then: it is refused, naming the variable and what would do
    let refusal = refused.expect_err("yes is neither on nor off").to_string();
    assert!(
        refusal.contains(WEAVELING_SIGN_IN_OVER_PLAIN_HTTP) && refusal.contains("on or off"),
        "{refusal}"
    );
}

#[test]
fn the_example_names_only_keys_the_server_knows() {
    // given: the example settings file with every key it shows written in
    let folder = a_folder();
    let example = include_str!("../../../../weaveling.example.toml");
    let written: String = example
        .lines()
        .map(|line| {
            match line.strip_prefix("# ").filter(|key| {
                key.split_once(" = ")
                    .is_some_and(|(name, _)| !name.contains(' '))
            }) {
                Some(key) => key,
                None => line,
            }
        })
        .map(|line| {
            format!(
                "{line}
"
            )
        })
        .collect();
    a_file(&folder, BESIDE, &written);

    // when: the settings are read
    let read = Settings::read(no_arguments(), variables(&[]), &folder);

    // then: every key is one the server reads
    assert!(
        read.is_ok(),
        "the example is where an operator learns the keys, so a key it names and the server refuses would stop their first start: {read:?}"
    );
}

#[test]
fn numbers_and_truths_in_the_file_are_read_as_their_settings_are() {
    // given: a settings file writing a share as a number and accounts as a truth
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[accounts]\nenabled = false\n\n[testing]\nflaky = 0.25\n",
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: they read as on/off and a share
    assert_eq!(settings.accounts().expect("off"), Accounts::Off);
    assert!(settings.flakiness().expect("a share").is_some());
}

const A_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

#[test]
fn without_a_totp_key_there_is_none() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: there is no key
    assert!(settings.totp_key().expect("none is fine").is_none());
}

#[test]
fn a_totp_key_is_given_itself_or_in_a_file_of_its_own() {
    // given: a file holding a key, with a line break after it
    let folder = a_folder();
    let key_file = a_file(&folder, "totp.key", &format!("{A_KEY}\n"));

    // when: the key is given by a variable
    let given = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY, A_KEY)]),
        &folder,
    )
    .expect("a key is read");
    // then: there is a key
    assert!(given.totp_key().expect("a key").is_some());
    // when: it is given as the file by a variable
    let in_file = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY_FILE, &key_file.display().to_string())]),
        &folder,
    )
    .expect("the file is read");
    // then: there is a key
    assert!(in_file.totp_key().expect("a key").is_some());
    // when: it is given as the file by the settings file
    a_file(
        &folder,
        BESIDE,
        &format!("[accounts]\ntotp_key_file = '{}'\n", key_file.display()),
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("both are read");
    // then: there is a key
    assert!(filed.totp_key().expect("a key").is_some());
}

#[test]
fn a_totp_key_is_shown_nowhere() {
    // given: settings with a key
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY, A_KEY)]),
        &folder,
    )
    .expect("a key is read");

    // expect: debugging the settings does not show it
    assert!(!format!("{settings:?}").contains(&A_KEY[..16]));
    // when: a key that cannot be read is given
    let refused = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY, "0123456789abcdef-not-a-key")]),
        &folder,
    )
    .expect("the variable is read")
    .totp_key()
    .expect_err("not 64 hexadecimal digits");
    // then: the refusal names where it was set, and not what it is
    let refusal = refused.to_string();
    assert!(refusal.contains(WEAVELING_TOTP_KEY), "{refusal}");
    assert!(!refusal.contains("0123456789abcdef"), "{refusal}");
}

#[test]
fn a_totp_key_given_both_itself_and_in_a_file_stops_the_start() {
    // given: a key and a file of one, both by variables
    let folder = a_folder();
    let key_file = a_file(&folder, "totp.key", A_KEY);

    // when: the settings are read
    let refused = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_TOTP_KEY, A_KEY),
            (WEAVELING_TOTP_KEY_FILE, &key_file.display().to_string()),
        ]),
        &folder,
    );

    // then: it is refused, naming both
    assert!(
        matches!(&refused, Err(Unsettled::Doubled(one, other)) if one == WEAVELING_TOTP_KEY && other == WEAVELING_TOTP_KEY_FILE),
        "which of two keys was meant cannot be guessed: {refused:?}"
    );
}

#[test]
fn a_totp_key_file_that_cannot_be_read_stops_the_start() {
    // given: a variable naming a file that is not there
    let folder = a_folder();

    // when: the settings are read
    let refused = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY_FILE, "missing.key")]),
        &folder,
    );

    // then: it is refused, naming the variable and the file
    assert!(
        matches!(&refused, Err(Unsettled::SecretFile(source, path, _)) if source == WEAVELING_TOTP_KEY_FILE && path.ends_with("missing.key")),
        "{refused:?}"
    );
}

#[test]
fn a_totp_key_by_variable_wins_over_the_files() {
    // given: a settings file giving a key
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[accounts]\ntotp_key = '0000000000000000000000000000000000000000000000000000000000000000'\n",
    );

    // when: the settings are read with the key by variable as well
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TOTP_KEY, "not a key")]),
        &folder,
    )
    .expect("all are read");

    // then: the variable's holds
    let refusal = settings
        .totp_key()
        .expect_err("the variable's is no key")
        .to_string();
    assert!(refusal.contains(WEAVELING_TOTP_KEY), "{refusal}");
}

#[test]
fn without_a_passkey_sealing_key_there_is_none() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: there is no key
    assert!(
        settings
            .passkey_sealing_key()
            .expect("none is fine")
            .is_none()
    );
}

#[test]
fn a_passkey_sealing_key_is_given_itself_or_in_a_file_of_its_own() {
    // given: a file holding a key, with a line break after it
    let folder = a_folder();
    let key_file = a_file(&folder, "sealing.key", &format!("{A_KEY}\n"));

    // when: the key is given by a variable
    let given = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_PASSKEY_SEALING_KEY, A_KEY)]),
        &folder,
    )
    .expect("a key is read");
    // then: there is a key
    assert!(given.passkey_sealing_key().expect("a key").is_some());
    // when: it is given as the file by the settings file
    a_file(
        &folder,
        BESIDE,
        &format!(
            "[accounts]\npasskey_sealing_key_file = '{}'\n",
            key_file.display()
        ),
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("both are read");
    // then: there is a key
    assert!(filed.passkey_sealing_key().expect("a key").is_some());
}

#[test]
fn a_passkey_sealing_key_is_shown_nowhere() {
    // given: settings with a key
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_PASSKEY_SEALING_KEY, A_KEY)]),
        &folder,
    )
    .expect("a key is read");

    // expect: debugging the settings does not show it
    assert!(!format!("{settings:?}").contains(&A_KEY[..16]));
    // when: a key that cannot be read is given
    let refused = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_PASSKEY_SEALING_KEY, "0123456789abcdef-not-a-key")]),
        &folder,
    )
    .expect("the variable is read")
    .passkey_sealing_key()
    .expect_err("not 64 hexadecimal digits");
    // then: the refusal names where it was set, and not what it is
    let refusal = refused.to_string();
    assert!(refusal.contains(WEAVELING_PASSKEY_SEALING_KEY), "{refusal}");
    assert!(!refusal.contains("0123456789abcdef"), "{refusal}");
}

#[test]
fn the_browser_tests_settings_hold_a_totp_key() {
    // given: the settings file the browser tests start the server with
    let folder = a_folder();
    let e2e = a_file(
        &folder,
        "e2e.toml",
        include_str!("../../../../clients/web/e2e/weaveling.toml"),
    );

    // when: the settings are read from it
    let settings = Settings::read(
        ["--config".to_owned(), e2e.display().to_string()],
        variables(&[]),
        &folder,
    )
    .expect("the file is read");

    // then: it holds a key, so two-step sign-in can be set up in every browser test
    assert!(settings.totp_key().expect("a key").is_some());
}

fn kept_on_disk() -> Backend {
    Backend::Sqlite {
        directory: PathBuf::from("data"),
    }
}

fn the_key(hex: &str) -> email::AddressKey {
    email::hex::read(hex)
        .and_then(|bytes| email::AddressKey::kept(&bytes))
        .expect("a key of 64 hexadecimal digits")
}

#[test]
fn an_address_key_is_given_itself_or_in_a_file_of_its_own() {
    // given: a file holding a key, with a line break after it
    let folder = a_folder();
    let key_file = a_file(
        &folder,
        "address.key",
        &format!(
            "{A_KEY}
"
        ),
    );

    // when: the key is given by a variable
    let given = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_ADDRESS_KEY, A_KEY)]),
        &folder,
    )
    .expect("a key is read");
    // then: the secrets hold it
    assert_eq!(
        given.secrets(&kept_on_disk()).expect("a key").address_key,
        the_key(A_KEY)
    );
    // when: it is given as the file by a variable
    let in_file = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_ADDRESS_KEY_FILE, &key_file.display().to_string())]),
        &folder,
    )
    .expect("the file is read");
    // then: the secrets hold it
    assert_eq!(
        in_file.secrets(&kept_on_disk()).expect("a key").address_key,
        the_key(A_KEY)
    );
    // when: it is given as the file by the settings file
    a_file(
        &folder,
        BESIDE,
        &format!(
            "[secrets]
address_key_file = '{}'
",
            key_file.display()
        ),
    );
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("both are read");
    // then: the secrets hold it
    assert_eq!(
        filed.secrets(&kept_on_disk()).expect("a key").address_key,
        the_key(A_KEY)
    );
}

#[test]
fn without_an_address_key_only_work_kept_in_memory_starts() {
    // given: no settings
    let folder = a_folder();
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // expect: work kept in memory draws a key of its own for each run
    assert_ne!(
        settings
            .secrets(&Backend::InMemory)
            .expect("drawn")
            .address_key,
        settings
            .secrets(&Backend::InMemory)
            .expect("drawn")
            .address_key
    );
    // and: work kept in a database or in files does not start, as a key drawn anew would be lost at the next start
    for backend in [
        kept_on_disk(),
        Backend::Postgres {
            server: "postgres://localhost/weaveling".to_owned(),
            pool_per_feature: POOL_PER_FEATURE,
        },
    ] {
        let refused = settings.secrets(&backend).expect_err("no key is set");
        assert_eq!(refused, UnsetSecrets::NoAddressKey);
        assert!(
            refused.to_string().contains(WEAVELING_ADDRESS_KEY_FILE),
            "{refused}"
        );
    }
}

#[test]
fn an_address_key_that_cannot_be_read_stops_the_start_without_showing_it() {
    // given: a key that is no 64 hexadecimal digits
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_ADDRESS_KEY, "0123456789abcdef-not-a-key")]),
        &folder,
    )
    .expect("the variable is read");

    // when: the secrets are asked for
    let refused = settings
        .secrets(&Backend::InMemory)
        .expect_err("not 64 hexadecimal digits")
        .to_string();

    // then: the refusal names where it was set, and not what it is
    assert!(refused.contains(WEAVELING_ADDRESS_KEY), "{refused}");
    assert!(!refused.contains("0123456789abcdef"), "{refused}");
    // and: debugging the settings does not show it either
    assert!(!format!("{settings:?}").contains("0123456789abcdef"));
}

#[test]
fn the_browser_tests_settings_hold_an_address_key() {
    // given: the settings file the browser tests start the server with
    let folder = a_folder();
    let e2e = a_file(
        &folder,
        "e2e.toml",
        include_str!("../../../../clients/web/e2e/weaveling.toml"),
    );

    // when: the settings are read from it
    let settings = Settings::read(
        ["--config".to_owned(), e2e.display().to_string()],
        variables(&[]),
        &folder,
    )
    .expect("the file is read");

    // then: it holds a key, so the browser tests keeping their work in files start
    assert!(settings.secrets(&kept_on_disk()).is_ok());
}

#[test]
fn without_a_public_url_no_key_can_be_added() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: no key ceremonies are held
    assert!(settings.key_ceremonies().expect("none is fine").is_none());
}

#[test]
fn a_public_url_is_read_from_the_file_and_a_variable_wins_over_it() {
    // given: a settings file naming where the instance is served
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[server]\npublic_url = \"https://weaveling.example.com\"\n",
    );

    // when: the settings are read
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: keys can be made for it
    assert!(filed.key_ceremonies().expect("an address").is_some());
    // when: a variable names an address keys cannot be bound to
    let refused = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_PUBLIC_URL, "http://weaveling.example.com")]),
        &folder,
    )
    .expect("both are read")
    .key_ceremonies();
    // then: the variable's is the one refused, saying why
    let refusal = refused.expect_err("http away from localhost").to_string();
    assert!(
        refusal.contains(WEAVELING_PUBLIC_URL) && refusal.contains("https"),
        "{refusal}"
    );
}

#[test]
fn a_public_url_keys_cannot_be_bound_to_says_where_it_was_written() {
    // given: a settings file naming the instance by its IP address
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[server]\npublic_url = \"https://192.0.2.7\"\n",
    );

    // when: the key ceremonies are asked for
    let refused = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("the file itself is read")
        .key_ceremonies();

    // then: it is refused, naming the key, the value and the reason
    let refusal = refused.expect_err("an IP address").to_string();
    assert!(
        refusal.contains("server.public_url in")
            && refusal.contains("https://192.0.2.7")
            && refusal.contains("domain name"),
        "{refusal}"
    );
}

#[test]
fn no_client_is_handed_out_unless_one_is_named() {
    // given: no settings, and not started by cargo-leptos
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: the server hands out no client
    assert_eq!(settings.client(), None);
}

#[test]
fn the_client_is_named_by_the_file_a_variable_or_else_the_site_cargo_leptos_built() {
    // given: a settings file naming the client's folder
    let folder = a_folder();
    a_file(&folder, BESIDE, "[server]\nclient_dir = \"filed/site\"\n");

    // expect: the file's folder wins over the site cargo-leptos names
    let filed = Settings::read(
        no_arguments(),
        variables(&[("LEPTOS_SITE_ROOT", "target/site")]),
        &folder,
    )
    .expect("the file is read");
    assert_eq!(
        filed.client().map(|client| client.dir),
        Some(PathBuf::from("filed/site"))
    );
    // and: a variable wins over the file
    let told = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_CLIENT_DIR, "told/site")]),
        &folder,
    )
    .expect("all are read");
    assert_eq!(
        told.client().map(|client| client.dir),
        Some(PathBuf::from("told/site"))
    );
    // and: with nothing else, the site cargo-leptos built is handed out
    let built = Settings::read(
        no_arguments(),
        variables(&[("LEPTOS_SITE_ROOT", "target/site")]),
        &a_folder(),
    )
    .expect("a variable is read");
    assert_eq!(
        built.client().map(|client| client.dir),
        Some(PathBuf::from("target/site"))
    );
}

#[test]
fn the_page_reloads_on_changes_only_while_cargo_leptos_watches() {
    // given: a client named, and cargo-leptos telling its reload port
    let folder = a_folder();
    let reading = |watching: &str| {
        Settings::read(
            no_arguments(),
            variables(&[
                ("LEPTOS_SITE_ROOT", "target/site"),
                ("LEPTOS_RELOAD_PORT", "3001"),
                ("LEPTOS_WATCH", watching),
            ]),
            &folder,
        )
        .expect("variables are read")
        .client()
        .and_then(|client| client.changes_told_at)
    };

    // expect: while it watches, the port is told to the page
    assert_eq!(reading("true"), Some(3001));
    // and: otherwise nothing reloads
    assert_eq!(reading(""), None);
}

#[test]
fn mail_goes_to_the_log_only_when_the_file_or_a_variable_says_so() {
    // given: a file writing mail to the log
    let folder = a_folder();
    a_file(
        &folder,
        "weaveling.toml",
        "[mail]
log = true
",
    );

    // expect: mail goes to the log
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file beside is read");
    assert_eq!(settings.mailing(), Ok(Mailing::Logged));
    // and: the variable turns it off again
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_MAIL_LOG, "off")]),
        &folder,
    )
    .expect("the file beside is read");
    assert_eq!(settings.mailing(), Ok(Mailing::Nowhere));
}

#[test]
fn other_names_are_read_as_a_list_from_the_file_and_a_variable_wins_over_it() {
    // given: a settings file listing two names the instance is opened by
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[server]\nhosts = [\"mybox.local\", \"Writing.lan\"]\n",
    );

    // when: the settings are read
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: both are named, as they are compared
    assert_eq!(
        filed.hosts(),
        Ok(vec!["mybox.local".to_owned(), "writing.lan".to_owned()])
    );
    // when: a variable lists others, split by commas
    let varied = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_HOSTS, "attic.lan , ")]),
        &folder,
    )
    .expect("all are read");
    // then: the variable's are the ones named
    assert_eq!(varied.hosts(), Ok(vec!["attic.lan".to_owned()]));
}

#[test]
fn a_name_with_a_scheme_or_a_port_is_refused_saying_where_it_was_written() {
    // given: a variable naming a host as a URL, and one with its port
    let folder = a_folder();

    for written in ["https://mybox.local", "mybox.local:3000"] {
        // when: the names are asked for
        let refused = Settings::read(
            no_arguments(),
            variables(&[(WEAVELING_HOSTS, written)]),
            &folder,
        )
        .expect("the variable itself is read")
        .hosts();

        // then: it is refused, naming the variable and the name
        let refusal = refused.expect_err("no host name alone").to_string();
        assert!(
            refusal.contains(WEAVELING_HOSTS) && refusal.contains(written),
            "{refusal}"
        );
    }
}

#[test]
fn no_other_name_is_answered_unless_one_is_set() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: no other name is set
    assert_eq!(settings.hosts(), Ok(Vec::new()));
}

#[test]
fn mail_is_capped_at_two_hundred_an_hour_shared_out_and_twenty_invitations_by_each_unless_set() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: two hundred an hour, shared out as unless told
    assert_eq!(settings.mail_limit(), Ok(MailLimit::default()));
    let mail_limit = MailLimit::default();
    assert_eq!(mail_limit.shared.most(), 200);
    assert_eq!(mail_limit.shared.per(), time::Duration::hours(1));
}

fn shared_out(mails: u32, per: time::Duration, shares: &[(&str, u8)]) -> SharedRateLimit {
    SharedRateLimit::new(
        mails,
        per,
        shares
            .iter()
            .map(|(name, percent)| Share {
                name: (*name).to_owned(),
                percent: *percent,
            })
            .collect(),
    )
    .expect("the shares fit")
}

#[test]
fn a_cap_on_mail_is_read_from_the_file_and_a_variable_wins_over_it() {
    // given: a settings file limiting mail
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[mail]\nmost = 30\nper = \"1d\"\nshares = [\"codes=50\", \"notices=20\"]\n",
    );

    // when: the settings are read
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the file's mail_limit are taken
    assert_eq!(
        filed.mail_limit(),
        Ok(MailLimit {
            shared: shared_out(
                30,
                time::Duration::days(1),
                &[("codes", 50), ("notices", 20)]
            ),
        })
    );
    // when: a variable mail_limit it otherwise
    let varied = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_MAIL_MOST, "7"),
            (WEAVELING_MAIL_PER, "15min"),
            (WEAVELING_MAIL_SHARES, "guest-links=10"),
        ]),
        &folder,
    )
    .expect("all are read");
    // then: the variables' are taken
    assert_eq!(
        varied.mail_limit(),
        Ok(MailLimit {
            shared: shared_out(7, time::Duration::minutes(15), &[("guest-links", 10)]),
        })
    );
}

#[test]
fn a_mail_limit_set_alone_keeps_the_shares_unless_told() {
    // given: a settings file setting only how many mails each hour
    let folder = a_folder();
    a_file(&folder, BESIDE, "[mail]\nmost = 1000\n");

    // when: the mail limit is read
    let mail_limit = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("the file is read")
        .mail_limit()
        .expect("the mail limit is read");

    // then: the shares are as unless told, of the new limit
    assert_eq!(mail_limit.shared.limit_of("codes").most, 300);
    assert_eq!(mail_limit.shared.left_to_the_rest().most, 100);
}

#[test]
fn a_cap_on_mail_that_is_no_whole_number_above_nought_says_where_it_was_written() {
    // given: a settings file limiting mail at nought, and one at a share
    for written in ["0", "2.5"] {
        let folder = a_folder();
        a_file(&folder, BESIDE, &format!("[mail]\nmost = {written}\n"));

        // when: the mail limit is asked for
        let refused = Settings::read(no_arguments(), variables(&[]), &folder)
            .expect("the file itself is read")
            .mail_limit();

        // then: it is refused, naming the key and the value
        let refusal = refused.expect_err("no cap of that").to_string();
        assert!(
            refusal.contains("mail.most in") && refusal.contains(written),
            "{refusal}"
        );
    }
}

#[test]
fn a_stretch_for_mail_that_is_no_duration_from_a_second_to_a_day_says_where_it_was_written() {
    // given: a stretch unreadable, of nothing, and of more than a day
    for written in ["soon", "1", "0s", "2d"] {
        let folder = a_folder();

        // when: the mail limit is asked for
        let refused = Settings::read(
            no_arguments(),
            variables(&[(WEAVELING_MAIL_PER, written)]),
            &folder,
        )
        .expect("the variable itself is read")
        .mail_limit();

        // then: it is refused, naming the variable and the value
        let refusal = refused.expect_err("no stretch of that").to_string();
        assert!(
            refusal.contains(WEAVELING_MAIL_PER) && refusal.contains(written),
            "{written}: {refusal}"
        );
    }
}

#[test]
fn shares_of_mail_that_cannot_be_read_say_why() {
    // given: shares misshapen, of an unknown name, and of more than the whole
    for (written, told) in [
        ("codes", "write each as its name"),
        ("codes=lots", "write each as its name"),
        ("codes=101", "write each as its name"),
        ("spam=10", "the shares are codes, notices, guest-links"),
        ("codes=60, notices=41", "101%"),
        ("codes=10, codes=20", "named twice"),
    ] {
        let folder = a_folder();

        // when: the mail limit is asked for
        let refused = Settings::read(
            no_arguments(),
            variables(&[(WEAVELING_MAIL_SHARES, written)]),
            &folder,
        )
        .expect("the variable itself is read")
        .mail_limit();

        // then: it is refused, naming the variable and why
        let refusal = refused.expect_err("no shares of that").to_string();
        assert!(
            refusal.contains(WEAVELING_MAIL_SHARES) && refusal.contains(told),
            "{written}: {refusal}"
        );
    }
}

#[test]
fn a_pool_that_is_no_whole_number_above_nought_says_where_it_was_written() {
    // given: a settings file naming a pool of nought, and one of a share
    for written in ["0", "2.5"] {
        let folder = a_folder();
        a_file(
            &folder,
            BESIDE,
            &format!(
                "[storage]\ndatabase_url = \"postgres://localhost/weaveling\"\npool_per_feature = {written}\n"
            ),
        );

        // when: where the work is kept is asked for
        let refused = Settings::read(no_arguments(), variables(&[]), &folder)
            .expect("the file itself is read")
            .backend();

        // then: it is refused, naming the key and the value
        let refusal = refused.expect_err("no pool of that").to_string();
        assert!(
            refusal.contains("storage.pool_per_feature in") && refusal.contains(written),
            "{refusal}"
        );
    }
}

#[test]
fn an_upload_is_twenty_megabytes_at_most_an_account_a_gigabyte_and_nothing_else_is_capped_unless_set()
 {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: twenty megabytes an upload, a gigabyte an account, no cap on what is kept or on a project, and no folder of the operator's
    assert_eq!(
        settings.assets(),
        Ok(AssetSettings {
            most_each_upload: 20 * 1024 * 1024,
            most_kept: None,
            most_each_account: 1024 * 1024 * 1024,
            most_each_project: None,
            folder: None,
        })
    );
}

#[test]
fn what_assets_may_take_and_where_is_read_from_the_file_and_a_variable_wins_over_it() {
    // given: a settings file on assets
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[assets]\nmost_each_upload = \"5MB\"\nmost_kept = \"1.5 GB\"\nmost_each_account = \"50mb\"\nmost_each_project = \"4096KB\"\nfolder = \"/srv/assets\"\n",
    );

    // when: the settings are read
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the file's are taken, in bytes, whatever their unit
    assert_eq!(
        filed.assets(),
        Ok(AssetSettings {
            most_each_upload: 5 * 1024 * 1024,
            most_kept: Some(1536 * 1024 * 1024),
            most_each_account: 50 * 1024 * 1024,
            most_each_project: Some(4 * 1024 * 1024),
            folder: Some(PathBuf::from("/srv/assets")),
        })
    );
    // when: variables say otherwise
    let varied = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_ASSETS_MOST_EACH_UPLOAD, "1MB"),
            (WEAVELING_ASSETS_MOST_KEPT, "2GB"),
            (WEAVELING_ASSETS_MOST_EACH_ACCOUNT, "3MB"),
            (WEAVELING_ASSETS_MOST_EACH_PROJECT, "4KB"),
            (WEAVELING_ASSETS_FOLDER, "elsewhere"),
        ]),
        &folder,
    )
    .expect("all are read");
    // then: the variables' are taken
    assert_eq!(
        varied.assets(),
        Ok(AssetSettings {
            most_each_upload: 1024 * 1024,
            most_kept: Some(2 * 1024 * 1024 * 1024),
            most_each_account: 3 * 1024 * 1024,
            most_each_project: Some(4 * 1024),
            folder: Some(PathBuf::from("elsewhere")),
        })
    );
}

#[test]
fn a_size_for_assets_without_a_unit_or_of_nought_says_where_it_was_written_and_why() {
    // given: a settings file taking a number alone, nought, a comma, an unknown unit and more than can be counted
    for (written, why) in [
        ("20", "no unit"),
        ("\"20\"", "no unit"),
        ("\"0MB\"", "nought"),
        ("\"1,5GB\"", "a comma"),
        ("\"20 megs\"", "unknown unit megs"),
        ("\"99999999TB\"", "more than can be counted"),
    ] {
        let folder = a_folder();
        a_file(
            &folder,
            BESIDE,
            &format!("[assets]\nmost_kept = {written}\n"),
        );

        // when: the asset settings are asked for
        let refused = Settings::read(no_arguments(), variables(&[]), &folder)
            .expect("the file itself is read")
            .assets();

        // then: it is refused, naming the key, the value and what is wrong with it
        let refusal = refused.expect_err("no size of that").to_string();
        assert!(
            refusal.contains("assets.most_kept in")
                && refusal.contains(written.trim_matches('"'))
                && refusal.contains(why),
            "{refusal}"
        );
    }
}

#[test]
fn an_account_is_held_to_its_limit_only_where_there_are_accounts() {
    // given: assets settings with every limit set and a folder
    let assets = AssetSettings {
        most_each_upload: 5,
        most_kept: Some(100),
        most_each_account: 30,
        most_each_project: Some(40),
        folder: Some(PathBuf::from("/srv/assets")),
    };

    // when: what the assets are kept to is asked with accounts and without
    let with_accounts = assets.keeping(Accounts::On);
    let without = assets.keeping(Accounts::Off);

    // then: every limit is handed on, the account's only with accounts, and the folder alike
    assert_eq!(
        with_accounts.limits,
        Limits {
            each_upload: Some(5),
            instance: Some(100),
            each_account: Some(30),
            each_project: Some(40),
        }
    );
    assert_eq!(without.limits.each_account, None);
    assert_eq!(without.limits.each_upload, Some(5));
    assert_eq!(with_accounts.folder, Some(PathBuf::from("/srv/assets")));
}

fn mailing_set_by(set: &[(&str, &str)]) -> Result<Mailing, Unmailable> {
    Settings::read(no_arguments(), variables(set), &a_folder())
        .expect("the variables are read")
        .mailing()
}

#[test]
fn a_mail_server_is_read_from_the_file_its_password_from_a_file_of_its_own() {
    // given: a settings file naming a mail server, and a file holding its password
    let folder = a_folder();
    let password = a_file(
        &folder,
        "smtp.password",
        "re_secret
",
    );
    a_file(
        &folder,
        "weaveling.toml",
        &format!(
            "[mail]
from = 'Weaveling <mail@weaveling.example>'
smtp_host = 'smtp.weaveling.example'
smtp_port = 2465
smtp_security = 'StartTLS'
smtp_user = 'resend'
smtp_password_file = '{}'
",
            password.display()
        ),
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file beside is read");

    // then: mail is sent through the server, signed in with the password the file holds
    assert_eq!(
        settings.mailing(),
        Ok(Mailing::Smtp {
            from: "Weaveling <mail@weaveling.example>".to_owned(),
            server: mailing::SmtpServer {
                host: "smtp.weaveling.example".to_owned(),
                port: Some(2465),
                security: mailing::Security::StartTls,
                login: Some(mailing::SmtpLogin {
                    user: "resend".to_owned(),
                    password: "re_secret".to_owned(),
                }),
            },
        })
    );
}

#[test]
fn a_mail_server_is_read_from_variables_with_tls_and_its_usual_port_unless_set() {
    // when: a mail server is named by variables alone, without a login
    let mailing = mailing_set_by(&[
        (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
        (WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example"),
    ]);

    // then: mail is sent through it by TLS, at the port usual for it
    assert_eq!(
        mailing,
        Ok(Mailing::Smtp {
            from: "mail@weaveling.example".to_owned(),
            server: mailing::SmtpServer {
                host: "smtp.weaveling.example".to_owned(),
                port: None,
                security: mailing::Security::Tls,
                login: None,
            },
        })
    );
}

#[test]
fn a_mail_server_set_by_halves_stops_the_start_saying_what_is_missing() {
    // expect: a server without an address to send from is refused
    assert_eq!(
        mailing_set_by(&[(WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example")]),
        Err(Unmailable::Sending(UnreadableSending::NoFromAddress(
            WEAVELING_MAIL_SMTP_HOST.to_owned()
        )))
    );
    // and: a port, a security, a user or a password without a server
    for (name, value) in [
        (WEAVELING_MAIL_SMTP_PORT, "465"),
        (WEAVELING_MAIL_SMTP_SECURITY, "tls"),
        (WEAVELING_MAIL_SMTP_USER, "resend"),
        (WEAVELING_MAIL_SMTP_PASSWORD, "re_secret"),
    ] {
        assert_eq!(
            mailing_set_by(&[(name, value)]),
            Err(Unmailable::Sending(UnreadableSending::NoHost(
                name.to_owned()
            )))
        );
    }
    // and: a user without a password, and a password without a user
    let server = [
        (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
        (WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example"),
    ];
    assert_eq!(
        mailing_set_by(&[server[0], server[1], (WEAVELING_MAIL_SMTP_USER, "resend")]),
        Err(Unmailable::Sending(UnreadableSending::NoPassword(
            WEAVELING_MAIL_SMTP_USER.to_owned()
        )))
    );
    assert_eq!(
        mailing_set_by(&[
            server[0],
            server[1],
            (WEAVELING_MAIL_SMTP_PASSWORD, "re_secret")
        ]),
        Err(Unmailable::Sending(UnreadableSending::NoUser(
            WEAVELING_MAIL_SMTP_PASSWORD.to_owned()
        )))
    );
}

#[test]
fn a_mail_server_port_or_security_that_cannot_be_read_stops_the_start() {
    // given: a server
    let server = [
        (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
        (WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example"),
    ];

    // expect: a port that is none is refused
    for port in ["0", "65536", "smtp"] {
        assert_eq!(
            mailing_set_by(&[server[0], server[1], (WEAVELING_MAIL_SMTP_PORT, port)]),
            Err(Unmailable::Sending(UnreadableSending::Port(Setting::new(
                WEAVELING_MAIL_SMTP_PORT,
                port
            ))))
        );
    }
    // and: a security that is none
    assert_eq!(
        mailing_set_by(&[server[0], server[1], (WEAVELING_MAIL_SMTP_SECURITY, "ssl")]),
        Err(Unmailable::Sending(UnreadableSending::Security(
            Setting::new(WEAVELING_MAIL_SMTP_SECURITY, "ssl")
        )))
    );
}

#[test]
fn mail_is_sent_unencrypted_only_to_a_mail_server_on_this_machine() {
    // expect: plain to a server elsewhere is refused
    assert_eq!(
        mailing_set_by(&[
            (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
            (WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example"),
            (WEAVELING_MAIL_SMTP_SECURITY, "plain"),
        ]),
        Err(Unmailable::Sending(UnreadableSending::PlainAway(
            Setting::new(WEAVELING_MAIL_SMTP_SECURITY, "plain"),
            "smtp.weaveling.example".to_owned()
        )))
    );
    // and: to one on this machine it is fine
    for host in ["localhost", "127.0.0.1", "::1", "[::1]", "LocalHost"] {
        assert!(
            matches!(
                mailing_set_by(&[
                    (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
                    (WEAVELING_MAIL_SMTP_HOST, host),
                    (WEAVELING_MAIL_SMTP_SECURITY, "plain"),
                ]),
                Ok(Mailing::Smtp { .. })
            ),
            "{host} is this machine"
        );
    }
}

#[test]
fn a_mail_server_password_is_shown_nowhere() {
    // given: a mail server signed in to with a password, by variables
    let settings = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_MAIL_SMTP_USER, "resend"),
            (WEAVELING_MAIL_SMTP_PASSWORD, "re_secret"),
        ]),
        &a_folder(),
    )
    .expect("the variables are read");

    // expect: neither the settings nor the refusal for the missing server show it
    assert!(!format!("{settings:?}").contains("re_secret"));
    let refused = settings.mailing().expect_err("no server is named");
    assert!(!refused.to_string().contains("re_secret"), "{refused}");
}

#[test]
fn a_mail_server_password_given_both_itself_and_in_a_file_stops_the_start() {
    // given: a password and a file of one, both by variables
    let folder = a_folder();
    let password = a_file(&folder, "smtp.password", "re_secret");

    // when: the settings are read
    let refused = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_MAIL_SMTP_PASSWORD, "re_secret"),
            (
                WEAVELING_MAIL_SMTP_PASSWORD_FILE,
                &password.display().to_string(),
            ),
        ]),
        &folder,
    );

    // then: it is refused, naming both
    assert!(
        matches!(&refused, Err(Unsettled::Doubled(one, other)) if one == WEAVELING_MAIL_SMTP_PASSWORD && other == WEAVELING_MAIL_SMTP_PASSWORD_FILE),
        "{refused:?}"
    );
}

#[test]
fn resend_is_read_from_the_file_its_key_from_a_file_of_its_own_or_from_a_variable() {
    // given: a settings file naming resend, and a file holding its key
    let folder = a_folder();
    let key = a_file(
        &folder,
        "resend.key",
        "re_secret
",
    );
    a_file(
        &folder,
        "weaveling.toml",
        &format!(
            "[mail]
from = 'Weaveling <mail@weaveling.example>'
resend_key_file = '{}'
",
            key.display()
        ),
    );
    let resend = Ok(Mailing::Resend {
        from: "Weaveling <mail@weaveling.example>".to_owned(),
        key: mailing::ResendKey::new("re_secret"),
    });

    // expect: mail is sent through resend with the key the file holds
    let filed =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file beside is read");
    assert_eq!(filed.mailing(), resend);
    // and: by variables alone, too
    assert_eq!(
        mailing_set_by(&[
            (WEAVELING_MAIL_FROM, "Weaveling <mail@weaveling.example>"),
            (WEAVELING_MAIL_RESEND_KEY, "re_secret"),
        ]),
        resend
    );
}

#[test]
fn resend_set_beside_a_mail_server_or_without_an_address_stops_the_start() {
    // expect: resend and a mail server together are refused, naming both
    assert_eq!(
        mailing_set_by(&[
            (WEAVELING_MAIL_FROM, "mail@weaveling.example"),
            (WEAVELING_MAIL_SMTP_HOST, "smtp.weaveling.example"),
            (WEAVELING_MAIL_RESEND_KEY, "re_secret"),
        ]),
        Err(Unmailable::Sending(UnreadableSending::BothWays(
            WEAVELING_MAIL_SMTP_HOST.to_owned(),
            WEAVELING_MAIL_RESEND_KEY.to_owned()
        )))
    );
    // and: resend without the address mail is sent from
    assert_eq!(
        mailing_set_by(&[(WEAVELING_MAIL_RESEND_KEY, "re_secret")]),
        Err(Unmailable::Sending(UnreadableSending::NoFromAddress(
            WEAVELING_MAIL_RESEND_KEY.to_owned()
        )))
    );
}

#[test]
fn a_resend_key_is_shown_nowhere() {
    // given: resend set by variables, without an address to send from
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_MAIL_RESEND_KEY, "re_secret")]),
        &a_folder(),
    )
    .expect("the variables are read");

    // expect: neither the settings, the refusal nor the mailing set show it
    assert!(!format!("{settings:?}").contains("re_secret"));
    let refused = settings.mailing().expect_err("no address to send from");
    assert!(!refused.to_string().contains("re_secret"), "{refused}");
    let mailing = Mailing::Resend {
        from: "mail@weaveling.example".to_owned(),
        key: mailing::ResendKey::new("re_secret"),
    };
    assert!(!format!("{mailing:?} {mailing}").contains("re_secret"));
}

#[test]
fn messages_travel_in_the_database_unless_told_otherwise() {
    // given: no settings
    let folder = a_folder();

    // when: the settings are read
    let settings = Settings::read(no_arguments(), variables(&[]), &folder)
        .expect("nothing to read is no failure");

    // then: the messages travel in the database
    assert_eq!(settings.transport(), Ok(Transport::Database));
}

#[test]
fn a_file_sends_the_messages_over_nats_on_its_root() {
    // given: a file asking for NATS at a server, on a root of its own
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[messaging]\ntransport = \"nats\"\nnats_url = \"nats://broker:4222\"\nnats_root = \"loom\"\n",
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the messages travel over NATS there
    assert_eq!(
        settings.transport(),
        Ok(Transport::Nats {
            address: "nats://broker:4222".to_owned(),
            root: "loom".to_owned(),
            max_bytes: jetstream::MAX_BYTES,
        })
    );
}

#[test]
fn nats_without_a_root_takes_the_usual_one() {
    // given: variables asking for NATS without a root
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_TRANSPORT, "nats"),
            (WEAVELING_NATS_URL, "nats://broker:4222"),
        ]),
        &folder,
    )
    .expect("the variables are read");

    // then: the stream is named weaveling
    assert_eq!(
        settings.transport(),
        Ok(Transport::Nats {
            address: "nats://broker:4222".to_owned(),
            root: "weaveling".to_owned(),
            max_bytes: jetstream::MAX_BYTES,
        })
    );
}

#[test]
fn nats_without_a_server_says_which_to_set() {
    // given: a variable asking for NATS, and no server
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TRANSPORT, "nats")]),
        &folder,
    )
    .expect("the variable itself is read");

    // when: the transport is asked for
    let refusal = settings
        .transport()
        .expect_err("NATS cannot be reached without a server")
        .to_string();

    // then: it names the variable that asked and the one to set
    assert!(
        refusal.contains(WEAVELING_TRANSPORT) && refusal.contains(WEAVELING_NATS_URL),
        "{refusal}"
    );
}

#[test]
fn a_nats_server_with_the_database_transport_is_refused() {
    // given: a NATS server set, while the messages travel in the database
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_NATS_URL, "nats://broker:4222")]),
        &folder,
    )
    .expect("the variable itself is read");

    // when: the transport is asked for
    let refusal = settings
        .transport()
        .expect_err("a server nobody uses is a mistake to point out")
        .to_string();

    // then: it names the setting that is not used
    assert!(refusal.contains(WEAVELING_NATS_URL), "{refusal}");
}

#[test]
fn a_root_with_the_database_transport_is_refused() {
    // given: a file naming a root, while the messages travel in the database
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[messaging]\ntransport = \"database\"\nnats_root = \"loom\"\n",
    );
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: it is refused, naming the key
    assert!(matches!(
        settings.transport(),
        Err(UnreadableTransport::NatsUnused(source)) if source.contains("messaging.nats_root")
    ));
}

#[test]
fn an_unknown_transport_says_which_there_are() {
    // given: a variable asking for a transport there is not
    let folder = a_folder();
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_TRANSPORT, "kafka")]),
        &folder,
    )
    .expect("the variable itself is read");

    // when: the transport is asked for
    let refusal = settings
        .transport()
        .expect_err("only the database and NATS carry messages")
        .to_string();

    // then: it names the variable and both there are
    assert!(
        refusal.contains(WEAVELING_TRANSPORT)
            && refusal.contains("'database'")
            && refusal.contains("'nats'"),
        "{refusal}"
    );
}

fn nats_holding(max_bytes: &str) -> Settings {
    Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_TRANSPORT, "nats"),
            (WEAVELING_NATS_URL, "nats://broker:4222"),
            (WEAVELING_NATS_MAX_BYTES, max_bytes),
        ]),
        &a_folder(),
    )
    .expect("the variables are read")
}

fn max_bytes_of(settings: &Settings) -> u64 {
    match settings.transport() {
        Ok(Transport::Nats { max_bytes, .. }) => max_bytes,
        other => panic!("the messages should travel on NATS, not {other:?}"),
    }
}

#[test]
fn the_stream_holds_a_gib_unless_told_otherwise() {
    // given: variables asking for NATS without a size
    let settings = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_TRANSPORT, "nats"),
            (WEAVELING_NATS_URL, "nats://broker:4222"),
        ]),
        &a_folder(),
    )
    .expect("the variables are read");

    // then: the stream holds 1 GiB at most
    assert_eq!(max_bytes_of(&settings), 1 << 30);
}

#[test]
fn the_stream_size_is_read_as_the_asset_sizes_are() {
    // given: sizes written in several units, in any case and with spaces
    let sizes = ["4096B", "64KiB", " 512 mb ", "1.5GB"];

    // when: each is read
    let read: Vec<u64> = sizes
        .iter()
        .map(|size| max_bytes_of(&nats_holding(size)))
        .collect();

    // then: each stands for its bytes
    assert_eq!(read, vec![4_096, 64 << 10, 512 << 20, 3 << 29]);
}

#[test]
fn a_file_sets_the_stream_size() {
    // given: a file asking for NATS with a size
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[messaging]\ntransport = \"nats\"\nnats_url = \"nats://broker:4222\"\nnats_max_bytes = \"256MB\"\n",
    );

    // when: the settings are read
    let settings =
        Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the stream holds that much
    assert_eq!(max_bytes_of(&settings), 256 << 20);
}

#[test]
fn an_unfit_stream_size_says_what_is_wrong_with_it() {
    // given: sizes that are none, nothing, without a unit or too much
    for (size, why) in [
        ("a lot", UnfitSize::Unreadable(UnreadableSize::NoNumber)),
        ("0MB", UnfitSize::Nought),
        ("4096", UnfitSize::Unreadable(UnreadableSize::NoUnit)),
        (
            "99999999999TB",
            UnfitSize::Unreadable(UnreadableSize::TooLarge),
        ),
    ] {
        // when: the transport is asked for
        let refused = nats_holding(size).transport();

        // then: it names the variable and what is wrong
        assert!(
            matches!(
                &refused,
                Err(UnreadableTransport::UnfitStreamSize { setting, why: refusal })
                    if setting.source.contains(WEAVELING_NATS_MAX_BYTES) && *refusal == why
            ),
            "{size}: {refused:?}"
        );
    }
}

#[test]
fn a_stream_size_with_the_database_transport_is_refused() {
    // given: a size set, while the messages travel in the database
    let settings = Settings::read(
        no_arguments(),
        variables(&[(WEAVELING_NATS_MAX_BYTES, "1GB")]),
        &a_folder(),
    )
    .expect("the variable itself is read");

    // then: it is refused, naming the variable
    assert!(matches!(
        settings.transport(),
        Err(UnreadableTransport::NatsUnused(source)) if source.contains(WEAVELING_NATS_MAX_BYTES)
    ));
}

#[test]
fn the_limits_are_read_from_the_file_and_a_variable_wins_over_them() {
    // given: a settings file with the largest request, the scenes of a project, a rate limit for each, over stretches of their own, and the free tries at signing in
    let folder = a_folder();
    a_file(
        &folder,
        BESIDE,
        "[limits]\nlargest_request = \"64KB\"\nprojects_each_account = 500\n\
         starting_projects = { most = 2, per = \"1d\" }\n\
         scenes_each_project = 50\n\
         each_ip_address = { most = 40, per = \"10min\" }\n\
         tries = { signing_in = 8 }\n\
         [limits.making_reading_copies]\nmost = 3\n\
         [limits.uploading]\nper = \"10min\"\n\
         [limits.giving_feedback]\nmost = 6\nper = \"30s\"\n\
         [limits.inviting]\nmost = 7\nper = \"2h\"\n",
    );

    // when: the settings are read
    let filed = Settings::read(no_arguments(), variables(&[]), &folder).expect("the file is read");

    // then: the file's are taken, and what it leaves out is as unless told
    assert_eq!(
        filed.limits(),
        Ok(InstanceLimits {
            largest_request: 64 * 1024,
            projects_each_account: 500,
            starting_projects: RateLimit {
                most: 2,
                per: time::Duration::days(1),
            },
            making_reading_copies: RateLimit::hourly(3),
            uploading: RateLimit {
                most: 100,
                per: time::Duration::minutes(10),
            },
            giving_feedback: RateLimit {
                most: 6,
                per: time::Duration::seconds(30),
            },
            inviting: RateLimit {
                most: 7,
                per: time::Duration::hours(2),
            },
            scenes_each_project: 50,
            reading_copies_each_project: 100,
            each_ip_address: RateLimit {
                most: 40,
                per: time::Duration::minutes(10),
            },
            tries: InstanceTries {
                signing_in: TriesLimit::free(8),
                ..InstanceTries::default()
            },
        })
    );
    // when: variables set the projects started and the largest request otherwise
    let varied = Settings::read(
        no_arguments(),
        variables(&[
            (WEAVELING_LIMITS_STARTING_PROJECTS_MOST, "9"),
            (WEAVELING_LIMITS_STARTING_PROJECTS_PER, "15min"),
            (WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT, "7"),
            (WEAVELING_LIMITS_LARGEST_REQUEST, "2MB"),
            (WEAVELING_LIMITS_READING_COPIES_EACH_PROJECT, "12"),
            (WEAVELING_LIMITS_TRIES_GUESSING_CODES, "20"),
        ]),
        &folder,
    )
    .expect("all are read");
    // then: the variables' are taken, and the file's others kept
    let limits = varied.limits().expect("all are readable");
    assert_eq!(
        limits.starting_projects,
        RateLimit {
            most: 9,
            per: time::Duration::minutes(15),
        }
    );
    assert_eq!(limits.projects_each_account, 7);
    assert_eq!(limits.largest_request, 2 * 1024 * 1024);
    assert_eq!(limits.giving_feedback.most, 6);
    assert_eq!(limits.reading_copies_each_project, 12);
    assert_eq!(limits.scenes_each_project, 50);
    // and: a tries limit set keeps how long its waits grow
    assert_eq!(
        limits.tries.guessing_codes,
        TriesLimit::free(20).waiting_at_most(time::Duration::days(1))
    );
    assert_eq!(limits.tries.signing_in, TriesLimit::free(8));
}

#[test]
fn a_limit_left_out_is_as_unless_told() {
    // given: no settings file
    let folder = a_folder();

    // expect: the limits unless told
    assert_eq!(
        Settings::read(no_arguments(), variables(&[]), &folder)
            .expect("nothing to read is no failure")
            .limits(),
        Ok(InstanceLimits::default())
    );
}

#[test]
fn a_limit_of_nought_unreadable_or_over_a_stretch_longer_than_a_day_is_refused_naming_where_it_was_written()
 {
    // given: no settings file
    let folder = a_folder();

    for (variable, written) in [
        (WEAVELING_LIMITS_UPLOADING_MOST, "0"),
        (WEAVELING_LIMITS_LARGEST_REQUEST, "0KB"),
        (WEAVELING_LIMITS_LARGEST_REQUEST, "1024"),
        (WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT, "0"),
        (WEAVELING_LIMITS_INVITING_PER, "2d"),
        (WEAVELING_LIMITS_GIVING_FEEDBACK_PER, "0s"),
        (WEAVELING_LIMITS_MAKING_READING_COPIES_PER, "soon"),
        (WEAVELING_LIMITS_SCENES_EACH_PROJECT, "many"),
        (WEAVELING_LIMITS_EACH_IP_ADDRESS_PER, "2d"),
        (WEAVELING_LIMITS_TRIES_SIGNING_IN, "0"),
    ] {
        // when: a variable sets it so
        let refused = Settings::read(no_arguments(), variables(&[(variable, written)]), &folder)
            .expect("the variable is read")
            .limits()
            .expect_err("it is refused");

        // then: the refusal names the variable
        assert!(refused.to_string().contains(variable), "{refused}");
    }
}
