/// The invitations an account takes up, answers or turns down.
mod invitations;
/// The accounts of this Weaveling instance, as its operator changes them.
mod operating;
/// The second step and the keys of the signed-in account, as the Security page changes them.
mod security;
/// Who is signed in, signing in and out, and answering the second step.
mod sessions;
/// Signing up, confirming the email, resetting the password and becoming the operator.
mod signing_up;
/// The signed-in account's picture, language and deletion, and the profiles of others.
mod your_account;

pub use invitations::{Answer, answer_invitation, decline_invitation, take_up_invitation};
pub use operating::{
    appoint_operator, dismiss_operator, keep_account_of, list_accounts, listed_account,
    lock_account, mark_for_deletion, remove_key_of, remove_totp, unlock_account, ways_in,
};
pub use security::{
    begin_adding_key, begin_setting_up_totp, choose_preferred_way, demote_key, draw_recovery_codes,
    finish_adding_key, finish_setting_up_totp, keys, promote_key, remove_key, rename_key,
    turn_off_totp,
};
pub use sessions::{
    answer_with_key, answer_with_recovery_code, answer_with_totp, begin_answering_with_key,
    begin_signing_in_with_passkey, current, sign_in, sign_in_with_passkey, sign_out,
};
pub use signing_up::{
    ask_to_reset_password, become_operator, reset_password, send_code_again, sign_up,
    sign_up_by_invitation, verify,
};
pub use your_account::{
    ask_deletion, change_picture, keep_account, keep_language, profile, remove_picture,
};

const ACCOUNTS: &str = "/api/accounts";
const SUBJECT: &str = "session";
const ACCOUNT: &str = "account";
