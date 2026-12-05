use eventsourcing::{Agent, AggregateId, ServiceError};
use transacting::Transaction;

use crate::about::About;
use crate::catalog::CataloguedFeedback;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::FeedbackCore;
use crate::id::FeedbackId;
use crate::piece::Deleter;

/// What cataloguing a piece found: kept as it stands, or about something gone, to be erased.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Catalogued {
    Kept,
    Orphaned,
}

impl FeedbackCore {
    /// Keeps a piece in the catalog as its events now leave it, or forgets it once it is deleted;
    /// the listener of its events calls this, apart from the transaction the piece changed in.
    /// Whoever follows its project live is told once it is committed, where it was given and not a draft,
    /// so they ask again only once the catalog shows the change; a piece kept already as it stands changes nothing
    /// and is told to nobody, as several events of one change are each heard.
    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        piece: &FeedbackId,
    ) -> Result<Catalogued, FeedbackError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let standing = match self
                .events
                .latest_within(transaction, &AggregateId::from(piece))
                .await
            {
                Ok(standing) => standing,
                Err(ServiceError::NotFound { .. }) => return Ok(Catalogued::Kept),
                Err(failure) => return Err(failure.into()),
            };
            let orphaned = !standing.state.is_deleted()
                && match standing.state.about() {
                    Some(about) => self.what_it_is_about_is_gone(about).await?,
                    None => false,
                };
            let Some(catalogued) = CataloguedFeedback::of(*piece, &standing.state)
                .filter(|_| !standing.state.is_deleted() && !orphaned)
            else {
                let forgotten = self.feedback.forget(transaction, piece).await?;
                if !standing.state.is_draft()
                    && let Some(subject) = forgotten
                {
                    self.followers.given_gone(
                        transaction,
                        standing.state.project(),
                        piece,
                        &subject,
                    );
                }

                return Ok(if orphaned {
                    Catalogued::Orphaned
                } else {
                    Catalogued::Kept
                });
            };
            if self.feedback.piece(piece).await?.as_ref() == Some(&catalogued) {
                return Ok(Catalogued::Kept);
            }
            self.feedback.keep(transaction, &catalogued).await?;
            if !catalogued.is_draft() {
                self.followers.given_changed(
                    transaction,
                    &catalogued.project,
                    &catalogued.id,
                    &catalogued.about.subject(),
                );
            }

            Ok(Catalogued::Kept)
        })
    }

    /// Whether what a piece is about is gone: its reading copy deleted, or the comment it replies to deleted.
    /// A piece heard of only after that was swept would be left behind, so it is erased once found so.
    pub(crate) async fn what_it_is_about_is_gone(
        &self,
        about: &About,
    ) -> Result<bool, FeedbackError> {
        if let Some(copy) = feedback::reading_copy_of(about) {
            return Ok(!self
                .copies
                .known(std::slice::from_ref(&copy))
                .await?
                .contains_key(&copy));
        }
        match about.replying_to() {
            Some(root) => match self.events.latest(&AggregateId::from(root)).await {
                Ok(standing) => Ok(standing.state.is_deleted()),
                Err(ServiceError::NotFound { .. }) => Ok(true),
                Err(failure) => Err(failure.into()),
            },
            None => Ok(false),
        }
    }

    /// Erases, as the system, a piece found about something gone, words and all.
    pub async fn erase_orphan(&self, piece: &FeedbackId) -> Result<(), FeedbackError> {
        match self.erased(*piece, Deleter::System, &Agent::System).await {
            Ok(()) | Err(FeedbackError::FeedbackNotThere) => Ok(()),
            Err(failure) => Err(failure),
        }
    }
}
