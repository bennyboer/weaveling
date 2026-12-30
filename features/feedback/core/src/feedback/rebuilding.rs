use std::str::FromStr;

use eventsourcing::{AccountId, AggregateId};
use transactions::Transaction;

use crate::error::FeedbackError;
use crate::feedback::{Catalogued, FeedbackCore};
use crate::id::FeedbackId;

/// The piece an id names, as a rebuild walks the ids. An id naming no piece is no piece there.
pub(crate) fn piece_named(id: &str) -> Result<FeedbackId, FeedbackError> {
    FeedbackId::from_str(id).map_err(|_| FeedbackError::FeedbackNotThere)
}

impl FeedbackCore {
    /// The ids of every piece recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn feedback_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<FeedbackId>, FeedbackError> {
        let after = after
            .map(crate::feedback::rebuilding::piece_named)
            .transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// The ids of every piece catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<FeedbackId>, FeedbackError> {
        let after = after
            .map(crate::feedback::rebuilding::piece_named)
            .transpose()?;

        Ok(self.feedback.ids_after(after, at_most).await?)
    }

    /// How many pieces are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, FeedbackError> {
        Ok(self.feedback.count().await?)
    }

    /// Catalogues a piece again from its stream, for a rebuild, and answers what cataloguing found,
    /// so a piece about something gone or of a writer who is gone is asked to be settled as the listener asks.
    /// A piece whose stream is gone is forgotten.
    pub async fn recatalogue(
        &self,
        within: Option<&mut Transaction>,
        piece: &str,
    ) -> Result<Catalogued, FeedbackError> {
        let id = crate::feedback::rebuilding::piece_named(piece)?;

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .service
                .latest_if_any(Some(&mut *transaction), &id)
                .await?
                .is_some()
            {
                return self.catalogue(Some(transaction), &id).await;
            }
            self.feedback.forget(transaction, &id).await?;

            Ok(Catalogued::Kept)
        })
    }

    /// The accounts whose watches are recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn watching_account_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<AccountId>, FeedbackError> {
        let after = after.map(AggregateId::from);

        Ok(self
            .watches
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| AccountId::from(id.as_str()))
            .collect())
    }

    /// The accounts that watch anything in the list, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_watching_account_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, FeedbackError> {
        Ok(self
            .watchers
            .ids_after(after.map(AccountId::from), at_most)
            .await?)
    }

    /// How many accounts watch anything in the list, for a rebuild to tell how far it is.
    pub async fn catalogued_watching_account_count(&self) -> Result<u64, FeedbackError> {
        Ok(self.watchers.count().await?)
    }

    /// Keeps in the list again what the account watches as its watches stand, for a rebuild.
    /// An account whose watches are gone watches nothing.
    pub async fn recatalogue_watches(&self, account: &str) -> Result<(), FeedbackError> {
        self.catalogue_watches(None, &AccountId::from(account))
            .await
    }
}
