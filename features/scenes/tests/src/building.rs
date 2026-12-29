use std::sync::Arc;

use access::AccessAuthorizer;
use authorizing::{AllowingEverything, Authorizer};
use belongings::InMemoryBelongings;
use clock::{Clock, FixedClock};
use projects_support::InMemoryKnownProjects;
use scenes_catalog::{InMemoryQuotationRestylingTasks, InMemorySceneCatalog};
use scenes_core::{
    QuotationRestylingTasks, Remembered, SceneCatalog, SceneStore, SceneStores, ScenesCore,
};
use scenes_store::InMemorySceneStore;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};
use trash_keeping::{InMemoryTrash, Trash};

use crate::kept::Kept;

/// Scenes held in memory, every store fresh, where everyone may do everything, at the moment 1 000.
/// A test names only what it changes, so a store added to the scenes is added here once.
pub fn scenes() -> ScenesBuilding {
    ScenesBuilding::default()
}

#[derive(Default)]
pub struct ScenesBuilding {
    tombstones: Option<InMemoryTombstones>,
    store: Option<Arc<dyn SceneStore>>,
    transactions: Option<Arc<dyn Transactions>>,
    catalog: Option<Arc<dyn SceneCatalog>>,
    tasks: Option<Arc<dyn QuotationRestylingTasks>>,
    trash: Option<Arc<dyn Trash>>,
    kept: Option<(AccessAuthorizer, Arc<dyn Authorizer>)>,
    clock: Option<Arc<dyn Clock>>,
}

impl ScenesBuilding {
    /// The tombstones the catalog, the belongings and the known projects share.
    pub fn tombstones(mut self, tombstones: InMemoryTombstones) -> Self {
        self.tombstones = Some(tombstones);
        self
    }

    pub fn store(mut self, store: Arc<dyn SceneStore>) -> Self {
        self.store = Some(store);
        self
    }

    pub fn transactions(mut self, transactions: Arc<dyn Transactions>) -> Self {
        self.transactions = Some(transactions);
        self
    }

    pub fn catalog(mut self, catalog: Arc<dyn SceneCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    pub fn tasks(mut self, tasks: Arc<dyn QuotationRestylingTasks>) -> Self {
        self.tasks = Some(tasks);
        self
    }

    pub fn trash(mut self, trash: Arc<dyn Trash>) -> Self {
        self.trash = Some(trash);
        self
    }

    /// Who may do what as the members kept say, rather than everyone everything.
    pub fn kept(mut self, kept: &Kept) -> Self {
        self.kept = Some((kept.access.clone(), kept.authorizer()));
        self
    }

    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    pub fn built(self) -> ScenesCore {
        let tombstones = self.tombstones.unwrap_or_default();
        let (access, authorizer) = self.kept.unwrap_or_else(|| {
            (
                crate::kept::heard_of_nobody(),
                Arc::new(AllowingEverything) as Arc<dyn Authorizer>,
            )
        });

        ScenesCore::new(
            SceneStores {
                store: self
                    .store
                    .unwrap_or_else(|| Arc::new(InMemorySceneStore::new())),
                transactions: self
                    .transactions
                    .unwrap_or_else(|| Arc::new(InMemoryTransactions::new())),
                catalog: self
                    .catalog
                    .unwrap_or_else(|| Arc::new(InMemorySceneCatalog::new(tombstones.clone()))),
                tombstones: Arc::new(tombstones.clone()),
                tasks: self
                    .tasks
                    .unwrap_or_else(|| Arc::new(InMemoryQuotationRestylingTasks::new())),
                trash: self.trash.unwrap_or_else(|| Arc::new(InMemoryTrash::new())),
            },
            Remembered {
                belongings: Arc::new(InMemoryBelongings::new(tombstones.clone())),
                projects: Arc::new(InMemoryKnownProjects::new(tombstones.clone())),
                access,
            },
            authorizer,
            self.clock
                .unwrap_or_else(|| Arc::new(FixedClock::new(clock::at(1_000)))),
        )
    }
}
