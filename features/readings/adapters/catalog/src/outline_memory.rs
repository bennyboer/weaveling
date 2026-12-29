use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use readings_core::{BookOutline, CatalogError, KnownBooks, OutlinedSection, ProjectLink};
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Default)]
struct Book {
    title: Option<(String, u64)>,
    language: Option<(Option<String>, u64)>,
    outline: Option<(Vec<OutlinedSection>, u64)>,
}

type Books = BTreeMap<ProjectLink, Book>;

const BOOK: &str = "book";

#[derive(Debug)]
pub struct InMemoryKnownBooks {
    books: Arc<RwLock<Books>>,
    tombstones: InMemoryTombstones,
}

impl InMemoryKnownBooks {
    /// Keeps the books in memory, and lays the tombstones of deleted books among the feature's own.
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            books: Arc::default(),
            tombstones,
        }
    }

    async fn is_gone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError> {
        self.tombstones
            .is_laid(Some(transaction), BOOK, project.as_str())
            .await
            .map_err(CatalogError::backend)
    }

    fn read(&self) -> RwLockReadGuard<'_, Books> {
        self.books.read().expect("outline catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Books> {
        self.books.write().expect("outline catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let books = self.read().clone();
        let into_books = self.books.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_books.write().expect("outline catalog lock poisoned") = books;
        })
        .map_err(CatalogError::backend)
    }
}

fn is_newer<T>(kept: &Option<(T, u64)>, version: u64) -> bool {
    kept.as_ref().is_none_or(|(_, held)| *held < version)
}

#[async_trait]
impl KnownBooks for InMemoryKnownBooks {
    async fn keep_outline(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        sections: &[OutlinedSection],
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self.is_gone(transaction, project).await? {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut books = self.write();
        let book = books.entry(project.clone()).or_default();
        if !is_newer(&book.outline, version) {
            return Ok(false);
        }
        book.outline = Some((sections.to_vec(), version));

        Ok(true)
    }

    async fn keep_title(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        title: &str,
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self.is_gone(transaction, project).await? {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut books = self.write();
        let book = books.entry(project.clone()).or_default();
        if !is_newer(&book.title, version) {
            return Ok(false);
        }
        book.title = Some((title.to_owned(), version));

        Ok(true)
    }

    async fn keep_language(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        language: Option<&str>,
        version: u64,
    ) -> Result<bool, CatalogError> {
        if self.is_gone(transaction, project).await? {
            return Ok(false);
        }
        self.undo_on_rollback(transaction)?;
        let mut books = self.write();
        let book = books.entry(project.clone()).or_default();
        if !is_newer(&book.language, version) {
            return Ok(false);
        }
        book.language = Some((language.map(str::to_owned), version));

        Ok(true)
    }

    async fn forget_book(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.tombstones
            .lay(transaction, BOOK, project.as_str(), at)
            .await
            .map_err(CatalogError::backend)?;
        self.undo_on_rollback(transaction)?;
        self.write().remove(project);

        Ok(())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<BookOutline>, CatalogError> {
        Ok(self.read().get(project).map(|book| BookOutline {
            title: book
                .title
                .as_ref()
                .map(|(title, _)| title.clone())
                .unwrap_or_default(),
            language: book
                .language
                .as_ref()
                .and_then(|(language, _)| language.clone()),
            sections: book
                .outline
                .as_ref()
                .map(|(sections, _)| sections.clone())
                .unwrap_or_default(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryKnownBooks, InMemoryTombstones, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryKnownBooks;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryKnownBooks::new(tombstones.clone()),
                tombstones,
                InMemoryTransactions::new(),
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.1
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::outline_suite::outline_conformance_tests!(InMemory);
}
