use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use comments_core::{
    Asked, CatalogError, CataloguedComment, CommentCatalog, CommentId, Counted, Order, Page,
    Pending, ProjectLink, Status, Subject, Visibility, WithTheirComments,
};
use eventsourcing::Agent;
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

/// Whether a reply the reader may see, given and not in the trash, waits on a piece.
fn replies_wait_on(pieces: &[CataloguedComment], piece: &CataloguedComment, asked: &Asked) -> bool {
    pieces.iter().any(|reply| {
        reply.about.subject() == Subject::Comment(piece.id)
            && reply.is_given()
            && (reply.visibility != Visibility::Private
                || asked.read_by.as_ref() == Some(&reply.written_by))
    })
}

#[derive(Debug, Default)]
pub struct InMemoryCommentCatalog {
    pieces: Arc<RwLock<Vec<CataloguedComment>>>,
    gone_writers: Arc<RwLock<HashMap<Agent, (WithTheirComments, OffsetDateTime)>>>,
}

impl InMemoryCommentCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Vec<CataloguedComment>> {
        self.pieces.read().expect("comments catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Vec<CataloguedComment>> {
        self.pieces.write().expect("comments catalog lock poisoned")
    }

    fn gone_writers(
        &self,
    ) -> RwLockWriteGuard<'_, HashMap<Agent, (WithTheirComments, OffsetDateTime)>> {
        self.gone_writers
            .write()
            .expect("comments catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let pieces = self.read().clone();
        let into_pieces = self.pieces.clone();
        let gone_writers = self.gone_writers().clone();
        let into_gone_writers = self.gone_writers.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_pieces.write().expect("comments catalog lock poisoned") = pieces;
            *into_gone_writers
                .write()
                .expect("comments catalog lock poisoned") = gone_writers;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl CommentCatalog for InMemoryCommentCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        piece: &CataloguedComment,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut pieces = self.write();

        match pieces.iter_mut().find(|kept| kept.id == piece.id) {
            Some(kept) => *kept = piece.clone(),
            None => pieces.push(piece.clone()),
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        piece: &CommentId,
    ) -> Result<Option<Subject>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut pieces = self.write();
        let forgotten = pieces
            .iter()
            .position(|kept| &kept.id == piece)
            .map(|at| pieces.remove(at).about.subject());

        Ok(forgotten)
    }

    async fn piece(
        &self,
        _within: Option<&mut Transaction>,
        piece: &CommentId,
    ) -> Result<Option<CataloguedComment>, CatalogError> {
        Ok(self.read().iter().find(|kept| &kept.id == piece).cloned())
    }

    async fn pieces(&self, pieces: &[CommentId]) -> Result<Vec<CataloguedComment>, CatalogError> {
        Ok(self
            .read()
            .iter()
            .filter(|kept| pieces.contains(&kept.id))
            .cloned()
            .collect())
    }

    async fn ids_after(
        &self,
        after: Option<CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let mut found: Vec<CommentId> = self
            .read()
            .iter()
            .map(|kept| kept.id)
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(CommentId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().len() as u64)
    }

    async fn drafts_of(
        &self,
        asked: &Asked,
        writer: &Agent,
    ) -> Result<Vec<CataloguedComment>, CatalogError> {
        let asked = &Asked {
            read_by: Some(writer.clone()),
            ..asked.clone()
        };
        let mut drafts: Vec<CataloguedComment> = self
            .read()
            .iter()
            .filter(|piece| piece.is_draft() && &piece.written_by == writer && asked.holds(piece))
            .cloned()
            .collect();
        drafts.sort_by_key(|piece| (piece.written_at, piece.id.to_string()));

        Ok(drafts)
    }

    async fn submitted(
        &self,
        asked: &Asked,
        status: Option<Status>,
        page: &Page,
    ) -> Result<Vec<CataloguedComment>, CatalogError> {
        let pieces = self.read();
        let mut found: Vec<CataloguedComment> = pieces
            .iter()
            .filter(|piece| {
                !piece.is_draft()
                    && asked.holds(piece)
                    && status.is_none_or(|status| status.holds(piece))
                    && (!piece.in_the_trash
                        || crate::comments_memory::replies_wait_on(&pieces, piece, asked))
            })
            .cloned()
            .collect();
        found.sort_by_key(|piece| (piece.submitted_at, piece.written_at, piece.id.to_string()));
        if page.order == Order::Newest {
            found.reverse();
        }
        let from = page
            .after
            .as_ref()
            .and_then(|after| {
                found
                    .iter()
                    .position(|piece| &piece.id.to_string() == after)
            })
            .map_or(0, |at| at + 1);

        Ok(found
            .into_iter()
            .skip(from)
            .take(page.at_most.unwrap_or(usize::MAX))
            .collect())
    }

    async fn pending(&self, asked: &Asked) -> Result<Pending, CatalogError> {
        let mut pending = Pending::default();
        for piece in self
            .read()
            .iter()
            .filter(|piece| piece.is_pending() && asked.holds(piece))
        {
            if let Some(scene) = piece.about.in_scene() {
                *pending.scenes.entry(scene.clone()).or_insert(0) += 1;
            }
            if let Some(section) = piece.about.on_section() {
                *pending.sections.entry(section.clone()).or_insert(0) += 1;
            }
            pending.total += 1;
        }

        Ok(pending)
    }

    async fn drafts_on(
        &self,
        subject: &Subject,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let mut found: Vec<CommentId> = self
            .read()
            .iter()
            .filter(|piece| piece.is_draft() && &piece.about.subject() == subject)
            .map(|piece| piece.id)
            .filter(|id| after.is_none_or(|after| id > after))
            .collect();
        found.sort();
        found.truncate(at_most);

        Ok(found)
    }

    async fn pieces_on(
        &self,
        subject: &Subject,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let mut found: Vec<CommentId> = self
            .read()
            .iter()
            .filter(|piece| &piece.about.subject() == subject)
            .map(|piece| piece.id)
            .filter(|id| after.is_none_or(|after| id > after))
            .collect();
        found.sort();
        found.truncate(at_most);

        Ok(found)
    }

    async fn given_by(
        &self,
        writer: &Agent,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let mut found: Vec<CommentId> = self
            .read()
            .iter()
            .filter(|piece| !piece.is_draft() && &piece.written_by == writer)
            .map(|piece| piece.id)
            .filter(|id| after.is_none_or(|after| id > after))
            .collect();
        found.sort();
        found.truncate(at_most);

        Ok(found)
    }

    async fn lay_tombstone_of_writer(
        &self,
        transaction: &mut Transaction,
        writer: &Agent,
        with_their_comments: WithTheirComments,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.gone_writers()
            .entry(writer.clone())
            .or_insert((with_their_comments, at));

        Ok(())
    }

    async fn what_gone_writer_asked_for_comments(
        &self,
        _within: Option<&mut Transaction>,
        writer: &Agent,
    ) -> Result<Option<WithTheirComments>, CatalogError> {
        Ok(self
            .gone_writers()
            .get(writer)
            .map(|(with_their_comments, _)| *with_their_comments))
    }

    async fn forget_writer_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut gone_writers = self.gone_writers();
        let mut old: Vec<(OffsetDateTime, Agent)> = gone_writers
            .iter()
            .filter(|(_, (_, laid_at))| *laid_at < before)
            .map(|(writer, (_, laid_at))| (*laid_at, writer.clone()))
            .collect();
        old.sort_by_key(|(laid_at, _)| *laid_at);
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, writer) in &old {
            gone_writers.remove(writer);
        }

        Ok(u64::try_from(old.len()).unwrap_or(u64::MAX))
    }

    async fn givers_in(&self, project: &ProjectLink) -> Result<Vec<Agent>, CatalogError> {
        let pieces = self.read();
        let mut given: Vec<&CataloguedComment> = pieces
            .iter()
            .filter(|piece| {
                piece.is_given()
                    && !piece.is_erased()
                    && piece.visibility != Visibility::Private
                    && !piece.about.subject().is_comment()
                    && &piece.project == project
            })
            .collect();
        given.sort_by_key(|piece| (piece.submitted_at, piece.written_at, piece.id.to_string()));
        let mut givers: Vec<Agent> = Vec::new();
        for piece in given {
            if !givers.contains(&piece.written_by) {
                givers.push(piece.written_by.clone());
            }
        }

        Ok(givers)
    }

    async fn replied_to_by_others(
        &self,
        comments: &[CommentId],
    ) -> Result<HashSet<CommentId>, CatalogError> {
        let pieces = self.read();

        Ok(pieces
            .iter()
            .filter(|given| comments.contains(&given.id))
            .filter(|given| {
                pieces.iter().any(|reply| {
                    reply.about.subject() == Subject::Comment(given.id)
                        && reply.is_given()
                        && !reply.is_erased()
                        && reply.visibility != Visibility::Private
                        && reply.written_by != given.written_by
                })
            })
            .map(|given| given.id)
            .collect())
    }

    async fn givers_on(&self, subject: &Subject) -> Result<Vec<Agent>, CatalogError> {
        let pieces = self.read();
        let threads: Vec<Subject> = pieces
            .iter()
            .filter(|piece| piece.about.subject() == *subject)
            .map(|piece| Subject::Comment(piece.id))
            .collect();
        let mut givers: Vec<Agent> = Vec::new();
        for piece in pieces.iter().filter(|piece| {
            piece.is_given()
                && !piece.is_erased()
                && piece.visibility != Visibility::Private
                && (piece.about.subject() == *subject || threads.contains(&piece.about.subject()))
        }) {
            if !givers.contains(&piece.written_by) {
                givers.push(piece.written_by.clone());
            }
        }

        Ok(givers)
    }

    async fn counted_on(
        &self,
        subjects: &[Subject],
        asker: &Agent,
    ) -> Result<Vec<Counted>, CatalogError> {
        let pieces = self.read();

        Ok(subjects
            .iter()
            .map(|subject| {
                let on: Vec<&CataloguedComment> = pieces
                    .iter()
                    .filter(|piece| {
                        &piece.about.subject() == subject
                            && (piece.visibility != Visibility::Private
                                || asker == &Agent::System
                                || &piece.written_by == asker)
                    })
                    .collect();

                Counted {
                    submitted: on.iter().filter(|piece| piece.is_given()).count(),
                    not_done: on.iter().filter(|piece| piece.is_pending()).count(),
                    your_drafts: on
                        .iter()
                        .filter(|piece| piece.is_draft() && &piece.written_by == asker)
                        .count(),
                    subject: subject.clone(),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::workbench::Workbench;

    struct InMemory(
        InMemoryCommentCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryCommentCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryCommentCatalog::new(),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::comments_suite::comments_conformance_tests!(InMemory);
}
