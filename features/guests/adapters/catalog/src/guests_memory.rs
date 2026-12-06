use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    AccessTokenDigest, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestSummary,
    Subject,
};
use time::OffsetDateTime;
use transacting::{Failure, Transaction};

/// The guests who joined, in memory.
#[derive(Default, Clone)]
pub struct InMemoryGuestCatalog {
    kept: Arc<Mutex<HashMap<GuestId, GuestSummary>>>,
}

impl InMemoryGuestCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn held(&self) -> MutexGuard<'_, HashMap<GuestId, GuestSummary>> {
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
        if kept.values().any(|other| {
            other.id != summary.id
                && other.who.access_token().is_some()
                && other.who.access_token() == summary.who.access_token()
        }) {
            return Err(CatalogError::Backend(
                "another guest has the same access token".into(),
            ));
        }
        if kept
            .get(&summary.id)
            .is_none_or(|known| known.version < summary.version)
        {
            kept.insert(summary.id, summary.clone());
        }

        Ok(())
    }

    async fn with_access_token(
        &self,
        digest: &AccessTokenDigest,
    ) -> Result<Option<GuestSummary>, CatalogError> {
        Ok(self
            .held()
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
            .values()
            .filter(|summary| summary.who.account() == Some(account))
            .cloned()
            .collect();
        joined.sort_by_key(|summary| Reverse((summary.joined_at, summary.id)));

        Ok(joined)
    }

    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError> {
        let mut due: Vec<(OffsetDateTime, GuestId)> = self
            .held()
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
            .values()
            .filter(|summary| &summary.subject == subject)
            .cloned()
            .collect();
        joined.sort_by_key(|summary| (summary.joined_at, summary.id));

        Ok(joined)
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
