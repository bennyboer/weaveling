use std::collections::HashMap;
use std::mem;

use accounts_core::{
    AccountId, Attempt, CodeDigest, CodePurpose, PendingVerification, SecretsError, Verifications,
};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl Verifications for InMemorySecrets {
    async fn issue(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        pending: &PendingVerification,
    ) -> Result<(), SecretsError> {
        let replaced = self
            .kept()
            .pending
            .insert((*account, purpose), pending.clone());
        let issued = (*account, purpose);
        self.undo_on_rollback(transaction, move |kept| match replaced {
            Some(before) => {
                kept.pending.insert(issued, before);
            }
            None => {
                kept.pending.remove(&issued);
            }
        })
    }

    async fn attempt(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        within: u32,
    ) -> Result<Attempt, SecretsError> {
        let attempt = match self.kept().pending.get_mut(&(*account, purpose)) {
            None => Attempt::Nothing,
            Some(pending) => {
                if pending.tried >= within {
                    Attempt::Exhausted
                } else {
                    pending.tried += 1;
                    Attempt::Counted(pending.clone())
                }
            }
        };
        if let Attempt::Counted(_) = attempt {
            let attempted = (*account, purpose);
            self.undo_on_rollback(transaction, move |kept| {
                if let Some(pending) = kept.pending.get_mut(&attempted) {
                    pending.tried -= 1;
                }
            })?;
        }

        Ok(attempt)
    }

    async fn close(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        purpose: CodePurpose,
        digest: &CodeDigest,
    ) -> Result<bool, SecretsError> {
        let key = (*account, purpose);
        let closed = {
            let mut kept = self.kept();
            let digest_matches = kept
                .pending
                .get(&key)
                .is_some_and(|pending| pending.digest == *digest);
            if digest_matches {
                kept.pending.remove(&key)
            } else {
                None
            }
        };
        let taken = closed.is_some();
        self.undo_on_rollback(transaction, move |kept| {
            if let Some(pending) = closed {
                kept.pending.insert(key, pending);
            }
        })?;

        Ok(taken)
    }
    async fn forget_codes_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let (forgotten, pending): (HashMap<_, _>, HashMap<_, _>) = mem::take(&mut kept.pending)
            .into_iter()
            .partition(|((holder, _), _)| holder == account);
        kept.pending = pending;
        self.undo_on_rollback(transaction, move |kept| kept.pending.extend(forgotten))
    }

    async fn forget_codes_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        let mut kept = self.kept();
        let mut run_out: Vec<(OffsetDateTime, (AccountId, CodePurpose))> = kept
            .pending
            .iter()
            .filter(|(_, pending)| pending.until < before)
            .map(|(issued, pending)| (pending.until, *issued))
            .collect();
        run_out.sort_by_key(|(until, _)| *until);
        run_out.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, issued) in &run_out {
            kept.pending.remove(issued);
        }

        Ok(u64::try_from(run_out.len()).unwrap_or(u64::MAX))
    }
}
