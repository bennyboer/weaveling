use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestSummary,
    Joiner, KnownAs, ProjectLink, Subject,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

/// The guests who joined, in memory, with a tombstone for each one forgotten.
#[derive(Default, Clone)]
pub struct InMemoryGuestCatalog {
    kept: Arc<Mutex<Guests>>,
}

#[derive(Default, Clone)]
struct Guests {
    listed: HashMap<GuestId, GuestSummary>,
    forgotten: HashMap<GuestId, OffsetDateTime>,
}

impl InMemoryGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn held(&self) -> MutexGuard<'_, Guests> {
        self.kept.lock().expect("the guests list lock poisoned")
    }

    /// Puts back what the list held, should the transaction be rolled back.
    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let held = self.held().clone();
        let into = self.kept.clone();

        transacting::memory::undo_on_rollback(transaction, move || {
            *into.lock().expect("the guests list lock poisoned") = held;
        })
        .map_err(|failure: Failure| CatalogError::Backend(Box::new(failure)))
    }
}

#[async_trait]
impl GuestCatalog for InMemoryGuestCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.held();
        if kept
            .forgotten
            .get(&summary.id)
            .is_some_and(|forgotten_at| summary.joined_at < *forgotten_at)
        {
            return Ok(());
        }
        if kept.listed.values().any(|other| {
            other.id != summary.id
                && other.who.access_token().is_some()
                && other.who.access_token() == summary.who.access_token()
        }) {
            return Err(CatalogError::Backend(
                "another guest has the same access token".into(),
            ));
        }
        if kept
            .listed
            .get(&summary.id)
            .is_none_or(|known| known.version < summary.version)
        {
            kept.listed.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn with_access_token(
        &self,
        digest: &AccessTokenDigest,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        Ok(self
            .held()
            .listed
            .values()
            .find(|summary| summary.who.access_token() == Some(digest))
            .cloned())
    }

    async fn joined_with(
        &self,
        invitation: &GuestInvitationId,
        email: &EmailAddress,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        Ok(self
            .held()
            .listed
            .values()
            .filter(|summary| {
                summary.invitation == *invitation && summary.who.email() == Some(email)
            })
            .max_by_key(|summary| (summary.joined_at, summary.id))
            .cloned())
    }

    async fn joined_by(&self, account: &AccountId) -> Result<Vec<GuestSummary>, CatalogError> {
        let mut joined: Vec<GuestSummary> = self
            .held()
            .listed
            .values()
            .filter(|summary| summary.who.account() == Some(account))
            .cloned()
            .collect();
        joined.sort_by_key(|summary| Reverse((summary.joined_at, summary.id)));

        Ok(joined)
    }

    async fn joined_through(
        &self,
        invitation: &GuestInvitationId,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut joined: Vec<GuestId> = self
            .held()
            .listed
            .values()
            .filter(|summary| summary.invitation == *invitation)
            .map(|summary| summary.id)
            .collect();
        joined.sort();

        Ok(joined)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.held();
        kept.listed.remove(guest);
        kept.forgotten.insert(*guest, at);

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.held();

        Ok(crate::memory::oldest_forgotten(
            &mut kept.forgotten,
            before,
            at_most,
        ))
    }

    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, GuestId)> = self
            .held()
            .listed
            .values()
            .filter(|summary| !summary.shut_out_settled)
            .filter_map(|summary| summary.shut_out_at.map(|at| (at, summary.id)))
            .filter(|(at, _)| *at < before)
            .collect();
        due.sort();
        due.truncate(at_most);

        Ok(due.into_iter().map(|(_, guest)| guest).collect())
    }

    async fn guests_on(&self, subject: &Subject) -> Result<Vec<GuestSummary>, CatalogError> {
        let mut joined: Vec<GuestSummary> = self
            .held()
            .listed
            .values()
            .filter(|summary| &summary.subject == subject)
            .cloned()
            .collect();
        joined.sort_by_key(|summary| (summary.joined_at, summary.id));

        Ok(joined)
    }

    async fn guests_known_as(
        &self,
        project: &ProjectLink,
        who: &KnownAs,
    ) -> Result<Vec<GuestSummary>, CatalogError> {
        let mut joined: Vec<GuestSummary> = self
            .held()
            .listed
            .values()
            .filter(|summary| &summary.project == project && joined_as(&summary.who, who))
            .cloned()
            .collect();
        joined.sort_by_key(|summary| (summary.joined_at, summary.id));

        Ok(joined)
    }
}

/// Whether someone joined as whom the project knows: as the same account, or leaving the same address.
fn joined_as(joiner: &Joiner, who: &KnownAs) -> bool {
    match (joiner, who) {
        (Joiner::Account(joined), KnownAs::Account(known)) => joined == known,
        (Joiner::Named { email, .. }, KnownAs::Address(known)) => email.as_ref() == Some(known),
        (Joiner::Account(_), KnownAs::Address(_)) | (Joiner::Named { .. }, KnownAs::Account(_)) => {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transacting::{InMemoryTransactions, Transactions};

    use super::InMemoryGuestCatalog;
    use crate::guests_suite::Workbench;

    struct InMemory(InMemoryGuestCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryGuestCatalog;

        async fn setup() -> Self {
            Self(InMemoryGuestCatalog::new(), InMemoryTransactions::new())
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::guests_suite::guests_conformance_tests!(InMemory);
}
