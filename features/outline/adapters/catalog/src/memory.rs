use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use outline_core::{
    Attachment, CatalogError, OutlineCatalog, OutlineId, OutlineSummary, ProjectLink,
};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Listed = HashMap<OutlineId, OutlineSummary>;

#[derive(Debug, Clone, Default)]
struct Attachments {
    by_outline: HashMap<OutlineId, Vec<Attachment>>,
    by_attachment: HashMap<Attachment, BTreeSet<OutlineId>>,
    indexed_as_of: HashMap<OutlineId, u64>,
    removed_since: HashMap<OutlineId, OffsetDateTime>,
}

#[derive(Debug)]
pub struct InMemoryOutlineCatalog {
    tombstones: InMemoryTombstones,
    listed: Arc<RwLock<Listed>>,
    attached: Arc<RwLock<Attachments>>,
}

impl InMemoryOutlineCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            tombstones,
            listed: Arc::default(),
            attached: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Listed> {
        self.listed.read().expect("outline catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Listed> {
        self.listed.write().expect("outline catalog lock poisoned")
    }

    fn read_attachments(&self) -> RwLockReadGuard<'_, Attachments> {
        self.attached.read().expect("outline catalog lock poisoned")
    }

    fn write_attachments(&self) -> RwLockWriteGuard<'_, Attachments> {
        self.attached
            .write()
            .expect("outline catalog lock poisoned")
    }

    fn attach(&self, outline: OutlineId, attachments: &[Attachment]) {
        let mut attached = self.write_attachments();
        let arriving: HashSet<&Attachment> = attachments.iter().collect();
        let left_behind = attached
            .by_outline
            .insert(outline, attachments.to_vec())
            .unwrap_or_default();

        for gone in left_behind
            .iter()
            .filter(|attachment| !arriving.contains(attachment))
        {
            let Some(holding) = attached.by_attachment.get_mut(gone) else {
                continue;
            };
            holding.remove(&outline);

            if holding.is_empty() {
                attached.by_attachment.remove(gone);
            }
        }

        for held in attachments {
            attached
                .by_attachment
                .entry(held.clone())
                .or_default()
                .insert(outline);
        }
    }

    fn kept(&self) -> HashSet<OutlineId> {
        let mut kept: HashSet<OutlineId> = self.read().keys().copied().collect();
        let attached = self.read_attachments();
        kept.extend(
            attached
                .by_outline
                .iter()
                .filter(|(_, held)| !held.is_empty())
                .map(|(outline, _)| *outline),
        );
        kept.extend(attached.indexed_as_of.keys().copied());
        kept.extend(attached.removed_since.keys().copied());

        kept
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let listed = self
            .listed
            .read()
            .expect("outline catalog lock poisoned")
            .clone();
        let attached = self
            .attached
            .read()
            .expect("outline catalog lock poisoned")
            .clone();
        let into_listed = self.listed.clone();
        let into_attached = self.attached.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_listed.write().expect("outline catalog lock poisoned") = listed;
            *into_attached
                .write()
                .expect("outline catalog lock poisoned") = attached;
        })
        .map_err(CatalogError::backend)
    }
}

#[async_trait]
impl OutlineCatalog for InMemoryOutlineCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &OutlineSummary,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self
            .tombstones
            .is_laid(
                Some(transaction),
                crate::OUTLINE_TOMBSTONE_KIND,
                &summary.id.to_string(),
            )
            .await
            .map_err(CatalogError::backend)?
        {
            return Ok(());
        }
        self.write().insert(summary.id, summary.clone());

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.tombstones
            .lay(
                transaction,
                crate::OUTLINE_TOMBSTONE_KIND,
                &outline.to_string(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;
        self.write().remove(outline);
        self.attach(*outline, &[]);
        self.write_attachments().removed_since.remove(outline);

        Ok(())
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<OutlineSummary>, CatalogError> {
        let mut found: Vec<OutlineSummary> = self
            .read()
            .values()
            .filter(|summary| &summary.project == project)
            .cloned()
            .collect();
        found.sort_by_key(|summary| summary.id);

        Ok(found)
    }

    async fn ids_after(
        &self,
        after: Option<OutlineId>,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        let mut found: Vec<OutlineId> = self
            .kept()
            .into_iter()
            .filter(|id| after.is_none_or(|last| id.to_string() > last.to_string()))
            .collect();
        found.sort_by_key(OutlineId::to_string);
        found.truncate(at_most);

        Ok(found)
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.kept().len() as u64)
    }

    async fn holds(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        version: u64,
        attachments: &[Attachment],
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        {
            let mut attached = self.write_attachments();
            if attached
                .indexed_as_of
                .get(&outline)
                .is_some_and(|indexed| *indexed > version)
            {
                return Ok(());
            }
            attached.indexed_as_of.insert(outline, version);
        }
        self.attach(outline, attachments);

        Ok(())
    }

    async fn outlines_holding(
        &self,
        _transaction: &mut Transaction,
        attachment: &Attachment,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        Ok(self
            .read_attachments()
            .by_attachment
            .get(attachment)
            .map(|holding| holding.iter().copied().collect())
            .unwrap_or_default())
    }

    async fn lay_tombstone(
        &self,
        transaction: &mut Transaction,
        attachment: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(
                transaction,
                crate::tombstone_kind_of(attachment),
                attachment.as_str(),
                at,
            )
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn held_though_tombstoned(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<Vec<Attachment>, CatalogError> {
        let held: Vec<Attachment> = self
            .read_attachments()
            .by_outline
            .get(&outline)
            .cloned()
            .unwrap_or_default();
        let mut found = Vec::new();
        for attachment in held {
            if self
                .tombstones
                .is_laid(
                    Some(&mut *transaction),
                    crate::tombstone_kind_of(&attachment),
                    attachment.as_str(),
                )
                .await
                .map_err(CatalogError::backend)?
            {
                found.push(attachment);
            }
        }
        found.sort_by(|one, other| one.as_str().cmp(other.as_str()));

        Ok(found)
    }

    async fn removed_since(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        since: Option<OffsetDateTime>,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let removed_since = &mut self.write_attachments().removed_since;
        match since {
            Some(since) => removed_since.insert(outline, clock::to_the_microsecond(since)),
            None => removed_since.remove(&outline),
        };

        Ok(())
    }

    async fn removed_by(
        &self,
        by: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        let mut found: Vec<(OffsetDateTime, OutlineId)> = self
            .read_attachments()
            .removed_since
            .iter()
            .filter(|(_, since)| **since <= by)
            .map(|(outline, since)| (*since, *outline))
            .collect();
        found.sort_by_key(|(since, outline)| (*since, outline.to_string()));

        Ok(found
            .into_iter()
            .take(at_most)
            .map(|(_, outline)| outline)
            .collect())
    }

    async fn forget_index_version(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write_attachments().indexed_as_of.remove(&outline);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    struct InMemory(
        InMemoryOutlineCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryOutlineCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryOutlineCatalog::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
