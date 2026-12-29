use accounts_core::{AccountId, CeremonyKind, KeyCeremoniesUnderWay, SecretsError, TokenDigest};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl KeyCeremoniesUnderWay for InMemorySecrets {
    async fn hold_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
        written: &str,
        begun_at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        self.undo_ceremony_on_rollback(transaction, &kept, account, kind)?;
        kept.key_ceremonies.insert(
            (*account, kind),
            (owing.cloned(), written.to_owned(), begun_at),
        );

        Ok(())
    }

    async fn take_ceremony(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        kind: CeremonyKind,
        owing: Option<&TokenDigest>,
    ) -> Result<Option<(String, OffsetDateTime)>, SecretsError> {
        let mut kept = self.kept();
        let held_for_them = kept
            .key_ceremonies
            .get(&(*account, kind))
            .is_some_and(|(held_for, _, _)| held_for.as_ref() == owing);
        if !held_for_them {
            return Ok(None);
        }
        self.undo_ceremony_on_rollback(transaction, &kept, account, kind)?;

        Ok(kept
            .key_ceremonies
            .remove(&(*account, kind))
            .map(|(_, written, begun_at)| (written, begun_at)))
    }

    async fn sign_in_used(&self, sign_in: &TokenDigest) -> Result<bool, SecretsError> {
        Ok(self.kept().used_sign_ins.contains_key(sign_in))
    }

    async fn first_use_of_sign_in(
        &self,
        transaction: &mut Transaction,
        sign_in: &TokenDigest,
        begun_at: OffsetDateTime,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        if kept.used_sign_ins.contains_key(sign_in) {
            return Ok(false);
        }
        let used = sign_in.clone();
        self.undo_on_rollback(transaction, move |kept| {
            kept.used_sign_ins.remove(&used);
        })?;
        kept.used_sign_ins.insert(sign_in.clone(), begun_at);

        Ok(true)
    }

    async fn forget_ceremonies_begun_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        let at_most = usize::try_from(at_most).unwrap_or(usize::MAX);
        let mut kept = self.kept();

        let mut ceremonies: Vec<((AccountId, CeremonyKind), OffsetDateTime)> = kept
            .key_ceremonies
            .iter()
            .filter(|(_, (_, _, begun_at))| *begun_at < before)
            .map(|(held, (_, _, begun_at))| (*held, *begun_at))
            .collect();
        ceremonies.sort_by_key(|(held, begun_at)| (*begun_at, held.0, held.1.as_str()));
        ceremonies.truncate(at_most);
        for (held, _) in &ceremonies {
            kept.key_ceremonies.remove(held);
        }

        let mut sign_ins: Vec<(TokenDigest, OffsetDateTime)> = kept
            .used_sign_ins
            .iter()
            .filter(|(_, begun_at)| **begun_at < before)
            .map(|(sign_in, begun_at)| (sign_in.clone(), *begun_at))
            .collect();
        sign_ins.sort_by(|one, other| (one.1, one.0.as_str()).cmp(&(other.1, other.0.as_str())));
        sign_ins.truncate(at_most);
        for (sign_in, _) in &sign_ins {
            kept.used_sign_ins.remove(sign_in);
        }

        Ok((ceremonies.len() + sign_ins.len()) as u64)
    }
}
