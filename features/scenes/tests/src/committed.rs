use async_trait::async_trait;
use scenes_core::{
    CatalogError, Page, ProjectLink, QuotationRestylingTaskError, QuotationRestylingTasks,
    SceneCatalog, SceneId, SceneTitle,
};
use time::OffsetDateTime;
use transactions::{InMemoryTransactions, Transaction, Transactions};

async fn begun() -> Transaction {
    InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed")
}

async fn finished(transaction: Transaction) {
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

#[async_trait]
pub trait Committed {
    async fn remember_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
    ) -> Result<(), CatalogError>;

    async fn retitle_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn note_opening_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn note_trashing_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError>;

    async fn forget_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;
}

#[async_trait]
impl<C: SceneCatalog + ?Sized> Committed for C {
    async fn remember_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let mut transaction = begun().await;
        self.remember(&mut transaction, id, project).await?;
        finished(transaction).await;

        Ok(())
    }

    async fn retitle_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = begun().await;
        self.retitle(&mut transaction, id, project, title, version)
            .await?;
        finished(transaction).await;

        Ok(())
    }

    async fn note_opening_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = begun().await;
        self.note_opening(&mut transaction, id, project, opening, version)
            .await?;
        finished(transaction).await;

        Ok(())
    }

    async fn note_trashing_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = begun().await;
        self.note_trashing(&mut transaction, id, project, in_the_trash, version)
            .await?;
        finished(transaction).await;

        Ok(())
    }

    async fn forget_committed(
        &self,
        id: SceneId,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let mut transaction = begun().await;
        self.forget(&mut transaction, id, project, at).await?;
        finished(transaction).await;

        Ok(())
    }
}

#[async_trait]
pub trait TasksCommitted {
    async fn begin_committed(
        &self,
        project: &ProjectLink,
        change: u64,
        total: u64,
    ) -> Result<bool, QuotationRestylingTaskError>;

    async fn progressed_committed(
        &self,
        project: &ProjectLink,
        change: u64,
        page: Page<'_>,
        finished: bool,
    ) -> Result<bool, QuotationRestylingTaskError>;
}

#[async_trait]
impl<K: QuotationRestylingTasks + ?Sized> TasksCommitted for K {
    async fn begin_committed(
        &self,
        project: &ProjectLink,
        change: u64,
        total: u64,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let mut transaction = begun().await;
        let begun = self
            .begin(&mut transaction, project, change, total, None)
            .await?;
        finished(transaction).await;

        Ok(begun)
    }

    async fn progressed_committed(
        &self,
        project: &ProjectLink,
        change: u64,
        page: Page<'_>,
        finished_all: bool,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let mut transaction = begun().await;
        let counted = self
            .progressed(&mut transaction, project, change, page, finished_all)
            .await?;
        finished(transaction).await;

        Ok(counted)
    }
}
