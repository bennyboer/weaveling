use guests_support::{InMemoryGuestAccess, KnownGuestAccess};
use readings_support::InMemoryKnownReadingCopies;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tombstones::{InMemoryTombstones, Tombstones};

use assets_catalog::{InMemoryAccountLimits, InMemoryAssetCatalog, InMemoryAssetUses};
#[cfg(served)]
use assets_contents::FolderContents;
use assets_contents::InMemoryContents;
use assets_core::{
    AccountLimits, AssetCatalog, AssetEvent, AssetStores, AssetUses, AssetsCore, Contents, Guards,
    InMemoryKnownProjects, ProjectParts, ReadingCopyParts, Remembered,
};
use assets_images::WebpImages;
use assets_messaging::{
    LetGuestsSeeListener, RememberOperatorsListener, RememberPeopleListener,
    RememberPicturesListener, RememberProjectNamesListener, RememberReadingCopyImagesListener,
    RememberRolesListener, RememberSceneImagesListener, RememberStandingListener,
    SweepAssetsOfDeletedOwnerListener,
};
use async_trait::async_trait;
use chores::{Chore, ChoreLeases, InMemoryChoreLeases};
use clock::Clock;
use eventsourcing::{EventStore, ForgetEndedStreams};
use limits::{ForgetOldTries, InMemoryThrottles, RateLimit, Throttles};
use outbox::Outbox;
use rebuilds_support::{InMemoryRebuildRuns, RebuildLists, RebuildRuns};
use tombstones::ForgetOldTombstones;
use transactions::Transactions;
use wiring::{
    Assembled, Context, EventSourced, Feature, Heard, Snapshots, Storage, Unprepared, Wired,
};

pub use assets_core::Limits;

const FOLDER: &str = "assets";

/// How old an asset's id must be before its stored pieces may be removed as strays.
/// An upload stores its pieces within seconds of making its id, so an hour is plenty.
const STRAYS_OLDER_THAN: time::Duration = time::Duration::HOUR;

/// Once a day, removes stored pieces that belong to no asset any more.
struct ForgetStrayContents {
    assets: AssetsCore,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl Chore for ForgetStrayContents {
    fn named(&self) -> &'static str {
        "forget-stray-asset-contents"
    }

    fn every(&self) -> Duration {
        Duration::from_secs(24 * 60 * 60)
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        Ok(self
            .assets
            .forget_stray_contents(self.clock.now() - STRAYS_OLDER_THAN)
            .await?)
    }
}

pub struct Ports {
    /// The leases its chores take, kept beside its own tables.
    pub chore_leases: Arc<dyn ChoreLeases>,
    pub events: Arc<dyn EventStore<AssetEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn AssetCatalog>,
    pub account_limits: Arc<dyn AccountLimits>,
    pub uses: Arc<dyn AssetUses>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub projects: ProjectParts,
    pub reading_copies: ReadingCopyParts,
    /// The tombstones the feature lays of what it remembers of other features.
    pub tombstones: Arc<dyn Tombstones>,
    pub contents: Arc<dyn Contents>,
    pub heard: Heard,
    pub outbox: Arc<dyn Outbox>,
    /// Where the rebuilds of its copies stand.
    pub rebuilds: Arc<dyn RebuildRuns>,
    pub limits: Limits,
    pub throttles: Arc<dyn Throttles>,
    /// How many assets one account may upload or copy in each stretch of time.
    pub uploading: RateLimit,
}

/// What the operator chose for assets.
/// It holds the limits for assets, and optionally a folder of their own to store them in.
/// Without that folder, assets are stored in the database or in the data's own folder.
#[derive(Debug, Clone)]
pub struct Keeping {
    pub limits: Limits,
    pub folder: Option<PathBuf>,
    /// How many assets one account may upload or copy in each stretch of time.
    pub uploading: RateLimit,
}

pub fn core(ports: &Ports, context: &Context) -> AssetsCore {
    AssetsCore::new(
        AssetStores {
            store: ports.events.clone(),
            tombstones: ports.tombstones.clone(),
            transactions: ports.transactions.clone(),
            catalog: ports.catalog.clone(),
            contents: ports.contents.clone(),
            images: Arc::new(WebpImages),
            throttles: ports.throttles.clone(),
        },
        Remembered {
            access: ports.heard.access.clone(),
            uses: ports.uses.clone(),
            guest_access: ports.guest_access.clone(),
            projects: ports.projects.clone(),
            reading_copies: ports.reading_copies.clone(),
        },
        Guards {
            authorizer: ports.heard.authorizer(context),
            account_limits: ports.account_limits.clone(),
        },
        context.clock.clone(),
    )
    .limited(ports.limits)
    .limiting_uploading(ports.uploading)
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = ports.heard.hearing(ports.transactions.clone());
    let assets = core(ports, context);

    let rebuild_lists = RebuildLists::of(
        "rebuild-asset-lists",
        AssetFeature::NAME,
        Vec::new(),
        rebuilds_support::Keeping {
            runs: ports.rebuilds.clone(),
            transactions: ports.transactions.clone(),
            outbox: ports.outbox.clone(),
            clock: context.clock.clone(),
        },
    )
    .copying(vec![Arc::new(assets_messaging::PROJECT_NAMES)]);
    let start_rebuilds = rebuild_lists.on_request("start-asset-rebuilds");
    let finish_rebuilds = rebuild_lists.on_restated("finish-asset-rebuilds");

    Wired::serving(assets_rest::router(assets.clone()))
        .listening(vec![
            Arc::new(hearing.inboxed(RememberRolesListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(RememberOperatorsListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(RememberPeopleListener::new(
                assets.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(hearing.inboxed(RememberProjectNamesListener::new(
                assets.clone(),
                ports.outbox.clone(),
                context.clock.clone(),
            ))),
            Arc::new(SweepAssetsOfDeletedOwnerListener::new(assets.clone())),
            Arc::new(hearing.inboxed(RememberPicturesListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(RememberSceneImagesListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(RememberReadingCopyImagesListener::new(assets.clone()))),
            Arc::new(hearing.inboxed(LetGuestsSeeListener::new(assets.clone()))),
            Arc::new(start_rebuilds),
            Arc::new(finish_rebuilds),
        ])
        .doing_chores(vec![
            Arc::new(ForgetEndedStreams::of(
                "forget-ended-assets",
                assets.clone(),
                |assets: AssetsCore, before, at_most| async move {
                    assets.forget_ended_assets(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(ForgetStrayContents {
                assets: assets.clone(),
                clock: context.clock.clone(),
            }),
            Arc::new(ForgetOldTombstones::of(
                "forget-old-asset-tombstones",
                assets.clone(),
                |assets: AssetsCore, before, at_most| async move {
                    assets.forget_tombstones_laid_before(before, at_most).await
                },
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-asset-hearings", context.clock.clone())),
            Arc::new(ForgetOldTries::new(
                "forget-old-asset-tries",
                ports.throttles.clone(),
                context.clock.clone(),
            )),
            Arc::new(rebuild_lists),
        ])
}

pub async fn assembled_assets(
    storage: &Storage,
    context: &Context,
    keeping: Keeping,
) -> Result<Assembled, Unprepared> {
    let ports_kept = wiring::ports::<AssetFeature>(storage, context).await?;
    let ports = ports_kept;
    let ports = Ports {
        limits: keeping.limits,
        uploading: keeping.uploading,
        contents: match keeping.folder {
            #[cfg(served)]
            Some(folder) => Arc::new(FolderContents::new(folder)),
            _ => ports.contents,
        },
        ..ports
    };
    let wired = AssetFeature::wire(&ports, context).await?;

    Ok(Assembled {
        named: AssetFeature::NAME,
        outbox: Some(ports.outbox.clone()),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
        chore_leases: ports.chore_leases.clone(),
    })
}

/// Returns the folder in which the data's own folder stores the assets.
/// It is next to the feature's database file.
pub fn beside(database: &Path) -> PathBuf {
    database
        .parent()
        .map(|data| data.join(FOLDER))
        .unwrap_or_else(|| PathBuf::from(FOLDER))
}

pub struct AssetFeature;

impl Feature for AssetFeature {
    const NAME: &'static str = "assets";

    type Ports = Ports;

    async fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::in_memory(
            Self::NAME,
            assets_store::codec(),
            assets_messaging::message_for,
            context,
            snapshots,
        )?;
        let tombstones = InMemoryTombstones::new();
        let catalog = Arc::new(InMemoryAssetCatalog::new());
        let account_limits = Arc::new(InMemoryAccountLimits::new());
        let uses = Arc::new(InMemoryAssetUses::new());
        let guest_access = Arc::new(InMemoryGuestAccess::new(tombstones.clone()));
        let projects = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let reading_copies = Arc::new(InMemoryKnownReadingCopies::new(tombstones.clone()));
        let contents = Arc::new(InMemoryContents::new());
        let part = |store: &str| format!("{}/{store}", Self::NAME);
        wiring::snapshots::join(snapshots, &part("catalog"), catalog.clone())?;
        wiring::snapshots::join(snapshots, &part("account-limits"), account_limits.clone())?;
        wiring::snapshots::join(snapshots, &part("uses"), uses.clone())?;
        wiring::snapshots::join(snapshots, &part("guest-access"), guest_access.clone())?;
        wiring::snapshots::join(snapshots, &part("projects"), projects.clone())?;
        wiring::snapshots::join(snapshots, &part("reading-copies"), reading_copies.clone())?;
        wiring::snapshots::join(snapshots, &part("tombstones"), Arc::new(tombstones.clone()))?;
        wiring::snapshots::join(snapshots, &part("contents"), contents.clone())?;

        Ok(Ports {
            chore_leases: Arc::new(InMemoryChoreLeases::new()),
            events,
            transactions,
            catalog,
            account_limits,
            uses,
            guest_access,
            projects: ProjectParts::of(projects),
            reading_copies: ReadingCopyParts::of(reading_copies),
            tombstones: Arc::new(tombstones),
            contents,
            heard: Heard::in_memory(Self::NAME, context, snapshots).await?,
            rebuilds: Arc::new(InMemoryRebuildRuns::new()),
            outbox,
            limits: Limits::default(),
            throttles: Arc::new(InMemoryThrottles::default()),
            uploading: assets_core::UPLOADING_ALLOWED,
        })
    }

    #[cfg(feature = "postgres")]
    async fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            assets_store::codec(),
            assets_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::PostgresChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(assets_catalog::PostgresAssetCatalog::new()),
            account_limits: Arc::new(assets_catalog::PostgresAccountLimits::new()),
            uses: Arc::new(assets_catalog::PostgresAssetUses::new()),
            guest_access: Arc::new(guests_support::PostgresGuestAccess::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::PostgresKnownProjects::new(
                pool.clone(),
            ))),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::PostgresKnownReadingCopies::new(pool.clone()),
            )),
            tombstones: Arc::new(tombstones::PostgresTombstones::new(pool.clone())),
            contents: Arc::new(assets_contents::PostgresContents::new(pool.clone())),
            heard: Heard::on_postgres(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::PostgresRebuildRuns::new(pool.clone())),
            outbox,
            limits: Limits::default(),
            throttles: Arc::new(limits::PostgresThrottles::new(pool)),
            uploading: assets_core::UPLOADING_ALLOWED,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::postgres::migrations(),
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            assets_catalog::postgres::migrations(),
            limits::postgres::migrations(),
            assets_contents::postgres::migrations(),
            guests_support::postgres::migrations(),
            projects_support::postgres::migrations(),
            rebuilds_support::postgres::migrations(),
            readings_support::postgres::migrations(),
            tombstones::postgres::migrations(),
        ]
        .into_iter()
        .chain(Heard::postgres_migrations())
        .collect()
    }

    #[cfg(feature = "sqlite")]
    async fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, Unprepared> {
        let folder = beside(pool.connect_options().get_filename());
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            assets_store::codec(),
            assets_messaging::message_for,
            context,
        );

        Ok(Ports {
            chore_leases: Arc::new(chores::SqliteChoreLeases::new(pool.clone())),
            events,
            transactions,
            catalog: Arc::new(assets_catalog::SqliteAssetCatalog::new()),
            account_limits: Arc::new(assets_catalog::SqliteAccountLimits::new()),
            uses: Arc::new(assets_catalog::SqliteAssetUses::new()),
            guest_access: Arc::new(guests_support::SqliteGuestAccess::new(pool.clone())),
            projects: ProjectParts::of(Arc::new(projects_support::SqliteKnownProjects::new(
                pool.clone(),
            ))),
            reading_copies: ReadingCopyParts::of(Arc::new(
                readings_support::SqliteKnownReadingCopies::new(pool.clone()),
            )),
            tombstones: Arc::new(tombstones::SqliteTombstones::new(pool.clone())),
            contents: Arc::new(FolderContents::new(folder)),
            heard: Heard::on_sqlite(Self::NAME, &pool, context).await?,
            rebuilds: Arc::new(rebuilds_support::SqliteRebuildRuns::new(pool.clone())),
            outbox,
            limits: Limits::default(),
            throttles: Arc::new(limits::SqliteThrottles::new(pool)),
            uploading: assets_core::UPLOADING_ALLOWED,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            chores::sqlite::migrations(),
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            assets_catalog::sqlite::migrations(),
            limits::sqlite::migrations(),
            guests_support::sqlite::migrations(),
            projects_support::sqlite::migrations(),
            rebuilds_support::sqlite::migrations(),
            readings_support::sqlite::migrations(),
            tombstones::sqlite::migrations(),
        ]
        .into_iter()
        .chain(Heard::sqlite_migrations())
        .collect()
    }

    fn chore_leases(ports: &Ports) -> Arc<dyn ChoreLeases> {
        ports.chore_leases.clone()
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    async fn wire(ports: &Ports, context: &Context) -> Result<Wired, wiring::Unprepared> {
        Ok(wire(ports, context))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_folder_of_the_data_keeps_the_assets_beside_their_database() {
        // expect: a folder named for the assets beside the file
        assert_eq!(
            beside(Path::new("/var/lib/weaveling/assets.sqlite")),
            PathBuf::from("/var/lib/weaveling/assets")
        );
        // and: beside where the server runs when the file is named alone
        assert_eq!(beside(Path::new("assets.sqlite")), PathBuf::from("assets"));
    }
}
