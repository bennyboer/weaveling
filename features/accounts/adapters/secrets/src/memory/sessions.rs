use std::collections::HashMap;
use std::mem;

use accounts_core::{AccountId, SecretsError, Session, Sessions, Stage, TokenDigest};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl Sessions for InMemorySecrets {
    async fn open(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        session: &Session,
    ) -> Result<(), SecretsError> {
        let replaced = self.kept().sessions.insert(digest.clone(), session.clone());
        let opened = digest.clone();
        self.undo_on_rollback(transaction, move |kept| match replaced {
            Some(before) => {
                kept.sessions.insert(opened, before);
            }
            None => {
                kept.sessions.remove(&opened);
            }
        })
    }

    async fn find(&self, digest: &TokenDigest) -> Result<Option<Session>, SecretsError> {
        Ok(self.kept().sessions.get(digest).cloned())
    }

    async fn extend(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        until: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let before = {
            let mut kept = self.kept();
            let Some(session) = kept.sessions.get_mut(digest) else {
                return Ok(());
            };
            if session.until >= until {
                return Ok(());
            }
            mem::replace(&mut session.until, until)
        };
        let extended = digest.clone();
        self.undo_on_rollback(transaction, move |kept| {
            if let Some(session) = kept.sessions.get_mut(&extended) {
                session.until = before;
            }
        })
    }

    async fn end(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<(), SecretsError> {
        let ended = self.kept().sessions.remove(digest);
        let digest = digest.clone();
        self.undo_on_rollback(transaction, move |kept| {
            if let Some(session) = ended {
                kept.sessions.insert(digest, session);
            }
        })
    }
    async fn end_every_session_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let (ended, open): (HashMap<_, _>, HashMap<_, _>) = mem::take(&mut kept.sessions)
            .into_iter()
            .partition(|(_, session)| session.account == *account);
        kept.sessions = open;
        self.undo_on_rollback(transaction, move |kept| kept.sessions.extend(ended))
    }

    async fn keep_newest_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        owing: bool,
        keep: usize,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let mut held: Vec<(OffsetDateTime, TokenDigest)> = kept
            .sessions
            .iter()
            .filter(|(_, session)| session.account == *account)
            .filter(|(_, session)| (session.stage == Stage::SecondFactorOwed) == owing)
            .map(|(digest, session)| (session.begun, digest.clone()))
            .collect();
        held.sort_by(|(one, one_digest), (other, other_digest)| {
            other
                .cmp(one)
                .then_with(|| other_digest.as_str().cmp(one_digest.as_str()))
        });
        let ended: HashMap<TokenDigest, Session> = held
            .into_iter()
            .skip(keep)
            .filter_map(|(_, digest)| kept.sessions.remove_entry(&digest))
            .collect();
        drop(kept);
        self.undo_on_rollback(transaction, move |kept| kept.sessions.extend(ended))
    }

    async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        let mut kept = self.kept();
        let mut run_out: Vec<(OffsetDateTime, TokenDigest)> = kept
            .sessions
            .iter()
            .filter(|(_, session)| session.until < before)
            .map(|(digest, session)| (session.until, digest.clone()))
            .collect();
        run_out.sort_by_key(|(until, _)| *until);
        run_out.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, digest) in &run_out {
            kept.sessions.remove(digest);
        }

        Ok(u64::try_from(run_out.len()).unwrap_or(u64::MAX))
    }
}
