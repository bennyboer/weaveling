use eventsourcing::Agent;
use transactions::Transaction;

use crate::about::About;
use crate::catalog::CataloguedComment;
use crate::comments;
use crate::comments::CommentsCore;
use crate::comments::sweeping::Settling;
use crate::error::CommentsError;
use crate::following::Hearers;
use crate::id::CommentId;
use crate::piece::Deleter;

/// What cataloguing a piece found: kept as it stands, about something gone, to be erased,
/// or written by a writer who is gone, to be settled as they asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Catalogued {
    Kept,
    Orphaned,
    LeftByWriterGone,
}

impl CommentsCore {
    /// Keeps a piece in the catalog as its events now leave it, or forgets it once it is deleted;
    /// the listener of its events calls this, apart from the transaction the piece changed in.
    /// Whoever follows its project live is told once it is committed, where it was given and not a draft,
    /// so they ask again only once the catalog shows the change. A piece only its writer sees is told to them alone,
    /// and one narrowed to them is told to the others as gone. A piece kept already as it stands changes nothing
    /// and is told to nobody, as several events of one change are each heard.
    /// A piece of a writer who is gone, not settled yet as they asked, was missed by the sweep that went before:
    /// words to be erased are not kept, and either way it is found to be settled.
    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        piece: &CommentId,
    ) -> Result<Catalogued, CommentsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let Some(standing) = self
                .service
                .latest_if_any(Some(&mut *transaction), piece)
                .await?
            else {
                return Ok(Catalogued::Kept);
            };
            let orphaned = !standing.state.is_deleted()
                && match standing.state.about() {
                    Some(about) => self.what_it_is_about_is_gone(transaction, about).await?,
                    None => false,
                };
            let settling = match self
                .comments
                .what_gone_writer_asked_for_comments(
                    Some(&mut *transaction),
                    standing.state.written_by(),
                )
                .await?
            {
                Some(with_their_comments) if !orphaned => {
                    comments::sweeping::how_to_settle_piece_of_gone_writer(
                        &standing.state,
                        with_their_comments,
                    )
                }
                _ => None,
            };
            let found = if orphaned {
                Catalogued::Orphaned
            } else if settling.is_some() {
                Catalogued::LeftByWriterGone
            } else {
                Catalogued::Kept
            };
            let withheld = orphaned || settling == Some(Settling::Erase);
            let kept = self.comments.piece(Some(&mut *transaction), piece).await?;
            let Some(catalogued) = CataloguedComment::of(*piece, &standing.state)
                .filter(|_| !standing.state.is_deleted() && !withheld)
            else {
                let forgotten = self.comments.forget(transaction, piece).await?;
                if !standing.state.is_draft()
                    && let Some(subject) = forgotten
                {
                    let hearers = match &kept {
                        Some(kept) => Hearers::of(kept.visibility, &kept.written_by),
                        None => {
                            Hearers::of(standing.state.visibility(), standing.state.written_by())
                        }
                    };
                    self.followers.given_gone(
                        transaction,
                        standing.state.project(),
                        piece,
                        &subject,
                        &hearers,
                    );
                }

                return Ok(found);
            };
            if kept.as_ref() == Some(&catalogued) {
                return Ok(found);
            }
            self.comments.keep(transaction, &catalogued).await?;
            if !catalogued.is_draft() {
                let hearers = Hearers::of(catalogued.visibility, &catalogued.written_by);
                let subject = catalogued.about.subject();
                if let Some(heard_before) = kept
                    .filter(|kept| !kept.is_draft())
                    .map(|kept| Hearers::of(kept.visibility, &kept.written_by))
                    .filter(|heard_before| {
                        heard_before == &Hearers::TheProject && heard_before != &hearers
                    })
                {
                    self.followers.given_gone(
                        transaction,
                        &catalogued.project,
                        &catalogued.id,
                        &subject,
                        &heard_before,
                    );
                }
                self.followers.given_changed(
                    transaction,
                    &catalogued.project,
                    &catalogued.id,
                    &subject,
                    &hearers,
                );
            }

            Ok(found)
        })
    }

    /// Whether what a piece is about is gone: its reading copy deleted, or the comment it replies to deleted.
    /// A piece heard of only after that was swept would be left behind, so it is erased once found so.
    pub(crate) async fn what_it_is_about_is_gone(
        &self,
        transaction: &mut Transaction,
        about: &About,
    ) -> Result<bool, CommentsError> {
        if let Some(copy) = comments::reading_copy_of(about) {
            return Ok(!self
                .known_reading_copies(Some(&mut *transaction), std::slice::from_ref(&copy))
                .await?
                .contains_key(&copy));
        }
        match about.replying_to() {
            Some(root) => Ok(self
                .service
                .latest_if_any(Some(&mut *transaction), root)
                .await?
                .is_none_or(|standing| standing.state.is_deleted())),
            None => Ok(false),
        }
    }

    /// Erases, as the system, a piece found about something gone, words and all.
    pub async fn erase_orphan(&self, piece: &CommentId) -> Result<(), CommentsError> {
        match self.erase(*piece, Deleter::System, &Agent::System).await {
            Ok(()) | Err(CommentsError::CommentNotThere) => Ok(()),
            Err(failure) => Err(failure),
        }
    }
}
