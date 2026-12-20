mod account_menu;
mod authenticator;
mod deletion_dialog;
pub mod deletion_pending;
pub mod invitation;
mod key_dialogs;
pub mod listing;
mod lock_dialog;
pub mod model;
mod profile_card;
mod recovery_note;
mod role_dialog;
mod roster;
pub mod security;
pub mod service;
pub mod sign_in;
pub mod unreachable;
mod ways_in_dialog;
pub mod your_account;

pub use account_menu::account_in_masthead;
pub use model::{
    HeldKey, KeyId, PendingDeletion, PreferredWay, Screen, SecondFactorInUse, SecondStepWay,
    SignInState, SignedInAccount, SigningUp, WaysIn,
};
pub use recovery_note::recovery_note;

use leptos::prelude::*;
use leptos::task;

use crate::shared::networking::http;
use crate::shared::networking::live;
use crate::speech::Speech;
use crate::speech::language::Language;

#[derive(Clone, Copy)]
pub struct CurrentSession {
    state: RwSignal<SignInState>,
    signing_up: RwSignal<SigningUp>,
    totp_offered: RwSignal<bool>,
    keys_offered: RwSignal<bool>,
    by_recovery_code: RwSignal<bool>,
}

impl CurrentSession {
    pub fn state(self) -> SignInState {
        self.state.get()
    }

    pub fn signing_up(self) -> SigningUp {
        self.signing_up.get()
    }

    pub fn keys_offered(self) -> bool {
        self.keys_offered.get()
    }

    pub fn totp_offered(self) -> bool {
        self.totp_offered.get()
    }

    pub fn signed_in_by_recovery_code(self) -> bool {
        self.by_recovery_code.get()
    }

    pub fn asked() -> Self {
        let session = Self {
            state: RwSignal::new(SignInState::Unknown),
            signing_up: RwSignal::new(SigningUp::Open),
            totp_offered: RwSignal::new(false),
            keys_offered: RwSignal::new(false),
            by_recovery_code: RwSignal::new(false),
        };
        http::when_no_longer_signed_in(move || session.state.set(SignInState::SignedOut));
        live::when_session_ended(move || session.state.set(SignInState::SignedOut));
        session.ask();

        session
    }

    pub fn ask_again(self) {
        self.state.set(SignInState::Unknown);
        self.ask();
    }

    /// Asks the server again who is signed in.
    /// Until the answer comes, the last known state stays shown.
    pub fn look_again(self) {
        self.ask();
    }

    fn ask(self) {
        task::spawn_local(async move {
            match service::current().await {
                Ok((state, mode)) => {
                    let accounts = mode.accounts.as_ref();
                    self.signing_up.set(crate::accounts::model::to_signing_up(
                        accounts.map(|accounts| accounts.sign_up.as_str()),
                    ));
                    self.totp_offered
                        .set(accounts.is_some_and(|accounts| accounts.can_set_up_totp));
                    self.keys_offered
                        .set(accounts.is_some_and(|accounts| accounts.can_add_keys));
                    self.state.set(state);
                }
                Err(_) => self.state.set(SignInState::Unreachable),
            }
        });
    }

    pub fn screen(self) -> Memo<Screen> {
        Memo::new(move |_| screen_for(&self.state.get()))
    }

    pub fn signed_in(self, account: SignedInAccount) {
        if account.deletion.is_some() {
            self.state.set(SignInState::DeletionPending(account));
            return;
        }
        self.state.set(SignInState::SignedIn(account));
    }

    pub fn owes_second_factor(self, account: SignedInAccount) {
        self.state.set(SignInState::OwingSecondFactor(account));
    }

    pub fn answered_by_recovery_code(self, account: SignedInAccount) {
        self.by_recovery_code.set(true);
        self.signed_in(account);
    }

    pub fn recovery_code_noted(self) {
        self.by_recovery_code.set(false);
    }

    /// Shows another picture for the signed-in account, or none.
    pub fn picture_shown(self, picture: Option<String>) {
        self.state.update(|state| {
            if let SignInState::SignedIn(account) = state {
                account.picture = picture;
            }
        });
    }

    /// Keeps the language as the signed-in account's, so its mails go out in it.
    /// Nobody signed in keeps nothing.
    pub fn speaks(self, language: Language) {
        let SignInState::SignedIn(account) = self.state.get_untracked() else {
            return;
        };
        if account.language == Some(language) {
            return;
        }
        self.state.update(|state| {
            if let SignInState::SignedIn(account) = state {
                account.language = Some(language);
            }
        });
        task::spawn_local(async move {
            _ = service::keep_language(language).await;
        });
    }

    pub fn became_operator(self) {
        self.state.update(|state| {
            if let SignInState::SignedIn(account) = state {
                account.operator = true;
            }
        });
    }

    fn sign_out(self) {
        task::spawn_local(async move {
            if service::sign_out().await.is_ok() {
                self.state.set(SignInState::SignedOut);
            }
        });
    }
}

/// Speaks the signed-in account's language, on whichever device it signs in.
/// An account without one keeps the language the page speaks.
pub fn follow_the_accounts_language(session: CurrentSession, speech: Speech) {
    Effect::new(move |_| {
        let SignInState::SignedIn(account) = session.state() else {
            return;
        };
        let spoken = untrack(|| speech.language());
        match account.language {
            Some(language) => {
                if language != spoken {
                    speech.speak(language);
                }
            }
            None => session.speaks(spoken),
        }
    });
}

fn screen_for(state: &SignInState) -> Screen {
    match state {
        SignInState::Unknown => Screen::Blank,
        SignInState::Unreachable => Screen::Unreachable,
        SignInState::SignedOut | SignInState::OwingSecondFactor(_) => Screen::SignIn,
        SignInState::DeletionPending(_) => Screen::DeletionPending,
        SignInState::NoAccounts | SignInState::SignedIn(_) => Screen::Work,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::model::AccountId;

    #[test]
    fn nothing_is_shown_until_the_server_has_said_who_is_signed_in() {
        // expect: a blank screen while it is unknown who is signed in
        assert_eq!(screen_for(&SignInState::Unknown), Screen::Blank);
    }

    #[test]
    fn a_server_that_cannot_be_reached_says_so() {
        // expect: an unreachable server shows as unreachable
        assert_eq!(
            screen_for(&SignInState::Unreachable),
            Screen::Unreachable,
            "a server out of reach is not one without accounts"
        );
    }

    #[test]
    fn signed_out_on_a_server_asks_to_sign_in() {
        // expect: signed out shows the sign in
        assert_eq!(screen_for(&SignInState::SignedOut), Screen::SignIn);
    }

    #[test]
    fn signed_in_or_without_accounts_shows_the_work() {
        // expect: without accounts the work shows
        assert_eq!(screen_for(&SignInState::NoAccounts), Screen::Work);
        // and: signed in it does too
        assert_eq!(
            screen_for(&SignInState::SignedIn(SignedInAccount {
                account: AccountId::from("account_1".to_owned()),
                name: "Ada".to_owned(),
                email: "ada@example.com".to_owned(),
                operator: false,
                second_factor: None,
                owes_second_factor: false,
                deletion: None,
                picture: None,
                language: None,
            })),
            Screen::Work
        );
    }

    #[test]
    fn a_session_signed_in_while_deletion_is_pending_shows_only_the_deletion() {
        // expect: an account to be deleted shows its deletion, not the work
        assert_eq!(
            screen_for(&SignInState::DeletionPending(SignedInAccount {
                account: AccountId::from("account_1".to_owned()),
                name: "Ada".to_owned(),
                email: "ada@example.com".to_owned(),
                operator: false,
                second_factor: None,
                owes_second_factor: false,
                deletion: Some(PendingDeletion {
                    until: time::macros::datetime!(2026-12-09 10:00 UTC),
                    by_the_operator: false,
                }),
                picture: None,
                language: None,
            })),
            Screen::DeletionPending
        );
    }
}
