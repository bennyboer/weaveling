use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard};

use accounts_core::{
    AccountId, CeremonyKind, CodePurpose, EmailAddress, InvitationTicket, KeptTotp, KeyCredential,
    KeyId, PasswordHash, PendingVerification, RecoveryCodeHash, SealedTotpSecret, SecondStepWay,
    SecretsError, Session, TokenDigest,
};
use time::OffsetDateTime;
use transactions::{Transaction, memory};

mod email_addresses;
mod invitation_tickets;
mod key_ceremonies;
mod key_credentials;
mod operators;
mod passwords;
mod second_factors;
mod sessions;
mod verifications;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Default)]
struct Kept {
    email_addresses: HashMap<EmailAddress, (AccountId, OffsetDateTime)>,
    passwords: HashMap<AccountId, PasswordHash>,
    pending: HashMap<(AccountId, CodePurpose), PendingVerification>,
    sessions: HashMap<TokenDigest, Session>,
    operator_code: Option<(TokenDigest, Option<AccountId>)>,
    operators: HashSet<AccountId>,
    invitation_tickets: HashMap<String, (TokenDigest, InvitationTicket)>,
    ended_invitations: HashSet<String>,
    retired_invitations: HashMap<String, OffsetDateTime>,
    totps: HashMap<AccountId, KeptTotpSecrets>,
    recovery_codes: HashMap<AccountId, Vec<RecoveryCodeHash>>,
    key_credentials: HashMap<AccountId, BTreeMap<KeyId, KeyCredential>>,
    answered_last_by: HashMap<AccountId, SecondStepWay>,
    key_ceremonies:
        HashMap<(AccountId, CeremonyKind), (Option<TokenDigest>, String, OffsetDateTime)>,
    used_sign_ins: HashMap<TokenDigest, OffsetDateTime>,
}

#[derive(Clone, Default)]
struct KeptTotpSecrets {
    in_use: Option<KeptTotp>,
    being_set_up: Option<SealedTotpSecret>,
}

#[derive(Default)]
pub struct InMemorySecrets {
    kept: Arc<Mutex<Kept>>,
}

impl InMemorySecrets {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().expect("the secrets are not poisoned")
    }

    fn undo_on_rollback(
        &self,
        transaction: &mut Transaction,
        restore: impl FnOnce(&mut Kept) + Send + 'static,
    ) -> Result<(), SecretsError> {
        let kept = self.kept.clone();

        memory::undo_on_rollback(transaction, move || {
            restore(&mut kept.lock().expect("the secrets are not poisoned"));
        })
        .map_err(SecretsError::backend)
    }

    fn undo_totp_on_rollback(
        &self,
        transaction: &mut Transaction,
        kept: &Kept,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let holder = *account;
        let factor = kept.totps.get(account).cloned();
        let codes = kept.recovery_codes.get(account).cloned();

        self.undo_on_rollback(transaction, move |kept| {
            restore(&mut kept.totps, holder, factor);
            restore(&mut kept.recovery_codes, holder, codes);
        })
    }
}

impl InMemorySecrets {
    fn undo_ceremony_on_rollback(
        &self,
        transaction: &mut Transaction,
        kept: &Kept,
        account: &AccountId,
        kind: CeremonyKind,
    ) -> Result<(), SecretsError> {
        let held = (*account, kind);
        let before = kept.key_ceremonies.get(&held).cloned();

        self.undo_on_rollback(transaction, move |kept| {
            restore(&mut kept.key_ceremonies, held, before);
        })
    }

    fn undo_credentials_on_rollback(
        &self,
        transaction: &mut Transaction,
        kept: &Kept,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let holder = *account;
        let credentials = kept.key_credentials.get(account).cloned();

        self.undo_on_rollback(transaction, move |kept| {
            restore(&mut kept.key_credentials, holder, credentials);
        })
    }
}

fn restore<K: Eq + Hash, V>(map: &mut HashMap<K, V>, key: K, before: Option<V>) {
    match before {
        Some(before) => {
            map.insert(key, before);
        }
        None => {
            map.remove(&key);
        }
    }
}
