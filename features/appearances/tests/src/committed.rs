use appearances_core::{AppearanceCatalog, CatalogError, Place, ProjectLink, Subject};
use async_trait::async_trait;
use time::OffsetDateTime;
use transacting::{InMemoryTransactions, Transactions};

#[async_trait]
pub trait Committed {
    /// Stores a subject as appearing in a place of the subject's own project, if that project is known.
    async fn remember_committed(
        &self,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget_committed(
        &self,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget_subject_committed(
        &self,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_place_committed(
        &self,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError>;

    async fn forget_tombstones_laid_before_committed(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn remember_project_committed(
        &self,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;
}

#[async_trait]
impl<C: AppearanceCatalog + ?Sized> Committed for C {
    async fn remember_committed(
        &self,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        if let Some(project) = self.project_of(subject).await? {
            self.remember_place_project(&mut transaction, place, &project)
                .await?;
        }
        self.remember(&mut transaction, subject, place, version)
            .await?;
        transaction.finish().await.map_err(CatalogError::backend)
    }

    async fn forget_committed(
        &self,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        self.forget(&mut transaction, subject, place, version)
            .await?;
        transaction.finish().await.map_err(CatalogError::backend)
    }

    async fn forget_subject_committed(
        &self,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        self.forget_subject(&mut transaction, subject, at).await?;
        transaction.finish().await.map_err(CatalogError::backend)
    }

    async fn forget_place_committed(
        &self,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        let appeared = self.forget_place(&mut transaction, place, at).await?;
        transaction.finish().await.map_err(CatalogError::backend)?;

        Ok(appeared)
    }

    async fn forget_tombstones_laid_before_committed(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        let forgotten = self
            .forget_tombstones_laid_before(&mut transaction, before, at_most)
            .await?;
        transaction.finish().await.map_err(CatalogError::backend)?;

        Ok(forgotten)
    }

    async fn remember_project_committed(
        &self,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .map_err(CatalogError::backend)?;
        self.remember_project(&mut transaction, subject, project)
            .await?;
        transaction.finish().await.map_err(CatalogError::backend)
    }
}
