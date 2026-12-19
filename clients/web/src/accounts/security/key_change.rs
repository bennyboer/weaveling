use std::future::Future;

use leptos::prelude::*;
use leptos::task;
use serde_json::Value;

use crate::accounts::authenticator::{self, NoKey};
use crate::accounts::security::Step;
use crate::accounts::{CurrentSession, HeldKey, KeyId, service};
use crate::shared::networking::problem::Refused;

/// What a key dialog is about.
/// It is either naming the key the browser just made, or changing a key the account already has.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum KeyDialog {
    Naming(Value),
    Renaming(HeldKey),
    Removing(HeldKey),
    Promoting(HeldKey),
    Demoting(HeldKey),
}

impl KeyDialog {
    fn into_held(self) -> Option<HeldKey> {
        match self {
            Self::Naming(_) => None,
            Self::Renaming(key)
            | Self::Removing(key)
            | Self::Promoting(key)
            | Self::Demoting(key) => Some(key),
        }
    }
}

/// The keys of the account as the page lists them, and what failed when they were asked for.
#[derive(Clone, Copy)]
pub(super) struct HeldKeys {
    pub(super) listed: RwSignal<Vec<HeldKey>>,
    refused: Refused,
}

impl HeldKeys {
    pub(super) fn asked(refused: Refused) -> Self {
        let keys = Self {
            listed: RwSignal::new(Vec::new()),
            refused,
        };
        keys.look();

        keys
    }

    /// Asks for the keys anew.
    fn look(self) {
        task::spawn_local(async move {
            match service::keys().await {
                Ok(held) => self.listed.set(held),
                Err(failed) => self.refused.tell(failed),
            }
        });
    }
}

/// A key being named or changed in a dialog, and what the page does once it is.
#[derive(Clone, Copy)]
pub(super) struct KeyChange {
    pub(super) shown: RwSignal<Option<KeyDialog>>,
    pub(super) refused: Refused,
    keys: HeldKeys,
    session: CurrentSession,
    step: RwSignal<Step>,
    said: RwSignal<Option<&'static str>>,
}

impl KeyChange {
    /// No key dialog shown yet, for the keys listed on the page.
    pub(super) fn of(
        keys: HeldKeys,
        session: CurrentSession,
        step: RwSignal<Step>,
        said: RwSignal<Option<&'static str>>,
    ) -> Self {
        Self {
            shown: RwSignal::new(None),
            refused: Refused::new(),
            keys,
            session,
            step,
            said,
        }
    }

    pub(super) fn open(self, dialog: KeyDialog) {
        self.shown.set(Some(dialog));
    }

    pub(super) fn close(self) {
        self.refused.clear();
        self.shown.set(None);
    }

    /// The id of the key in the dialog shown, if it is the dialog `wanted`.
    fn key_in(self, wanted: fn(&KeyDialog) -> bool) -> Option<KeyId> {
        self.shown
            .get_untracked()
            .filter(wanted)
            .and_then(KeyDialog::into_held)
            .map(|key| key.id)
    }

    /// The dialog closes, and the session and the keys are asked for anew.
    fn changed(self) {
        self.shown.set(None);
        self.session.look_again();
        self.keys.look();
    }

    /// Shows the recovery codes a change gave, or says it was done.
    fn codes_or_said(self, codes: Option<Vec<String>>, notice: &'static str, said: &'static str) {
        match codes {
            Some(codes) => self.step.set(Step::Keeping { codes, notice }),
            None => self.said.set(Some(said)),
        }
    }

    pub(super) fn name_the_new_key(self, name: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let answer = match self.shown.get_untracked() {
            Some(KeyDialog::Naming(answer)) => Some(answer),
            _ => None,
        };

        async move {
            let Some(answer) = answer else { return };
            match service::finish_adding_key(&name, answer).await {
                Ok(codes) => {
                    self.changed();
                    self.codes_or_said(codes, "key-added-with-codes", "key-added");
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    pub(super) fn rename(self, name: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let renamed = self.key_in(|shown| matches!(shown, KeyDialog::Renaming(_)));

        async move {
            let Some(id) = renamed else { return };
            match service::rename_key(&id, &name).await {
                Ok(()) => {
                    self.shown.set(None);
                    self.keys.look();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    pub(super) fn remove(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let removed = self.key_in(|shown| matches!(shown, KeyDialog::Removing(_)));

        async move {
            let Some(id) = removed else { return };
            match service::remove_key(&id, &password).await {
                Ok(()) => {
                    self.said.set(Some("key-removed"));
                    self.changed();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    pub(super) fn promote(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let promoted = self.key_in(|shown| matches!(shown, KeyDialog::Promoting(_)));

        async move {
            let Some(id) = promoted else { return };
            let asked = match service::begin_adding_key(true, Some(&id), &password).await {
                Ok(asked) => asked,
                Err(failed) => return self.refused.tell(failed),
            };
            let answer = match authenticator::made(&asked).await {
                Ok(answer) => answer,
                Err(not_made) => {
                    self.shown.set(None);
                    return self.said.set(Some(
                        crate::accounts::security::key_change::not_made_said(not_made),
                    ));
                }
            };
            match service::promote_key(&id, answer, &password).await {
                Ok(()) => {
                    self.said.set(Some("key-promoted"));
                    self.changed();
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }

    pub(super) fn demote(self, password: String) -> impl Future<Output = ()> + 'static {
        self.refused.clear();
        let demoted = self.key_in(|shown| matches!(shown, KeyDialog::Demoting(_)));

        async move {
            let Some(id) = demoted else { return };
            match service::demote_key(&id, &password).await {
                Ok(codes) => {
                    self.changed();
                    self.codes_or_said(codes, "key-demoted-with-codes", "key-demoted");
                }
                Err(failed) => self.refused.tell(failed),
            }
        }
    }
}

/// What is said when the browser made no key.
pub(super) fn not_made_said(not_made: NoKey) -> &'static str {
    match not_made {
        NoKey::Cancelled => "key-not-made",
        NoKey::HeldAlready => "key-held-here",
        NoKey::Failed => "key-failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_the_browser_made_no_key_is_said_in_its_own_words() {
        // expect: a cancelled key, one held already and a failure are each told apart
        assert_eq!(not_made_said(NoKey::Cancelled), "key-not-made");
        assert_eq!(not_made_said(NoKey::HeldAlready), "key-held-here");
        assert_eq!(not_made_said(NoKey::Failed), "key-failed");
    }
}
