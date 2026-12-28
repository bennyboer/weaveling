use std::future::Future;
use std::sync::Arc;

use admitting::Routes;
use live::Topic;
use messaging::Listener;
use outbox::Outbox;

use chores::{Chore, ChoreLeases, LeasedChores};
use snapshots::Snapshots;

use crate::{Context, Settling, Unprepared, Wired};

pub trait Feature {
    const NAME: &'static str;

    type Ports: Send;

    /// The feature's ports kept in memory.
    /// With `snapshots`, each store joins them and writes in transactions they hand out.
    fn in_memory(
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> impl Future<Output = Result<Self::Ports, Unprepared>> + Send;

    #[cfg(feature = "postgres")]
    fn on_postgres(
        pool: sqlx::PgPool,
        context: &Context,
    ) -> impl Future<Output = Result<Self::Ports, Unprepared>> + Send {
        let _ = (pool, context);

        std::future::ready(Err(Unprepared::NotBuiltIn {
            feature: Self::NAME,
            backend: "PostgreSQL",
        }))
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        Vec::new()
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(
        pool: sqlx::SqlitePool,
        context: &Context,
    ) -> impl Future<Output = Result<Self::Ports, Unprepared>> + Send {
        let _ = (pool, context);

        std::future::ready(Err(Unprepared::NotBuiltIn {
            feature: Self::NAME,
            backend: "SQLite",
        }))
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        Vec::new()
    }

    fn outbox(ports: &Self::Ports) -> Option<Arc<dyn Outbox>>;

    /// The leases the feature's chores take, kept beside its own tables.
    fn chore_leases(ports: &Self::Ports) -> Arc<dyn ChoreLeases>;

    fn wire(
        ports: &Self::Ports,
        context: &Context,
    ) -> impl Future<Output = Result<Wired, Unprepared>> + Send;
}

pub enum Storage {
    /// Kept in memory, every store joining the snapshots if there are any.
    InMemory(Option<Snapshots>),
    #[cfg(feature = "postgres")]
    Postgres(Arc<dyn crate::Databases>),
    #[cfg(feature = "sqlite")]
    Sqlite(Arc<dyn crate::sqlite::Files>),
}

impl Storage {
    /// How many connections each feature's pool holds at most.
    /// Kept in memory, there is no pool.
    pub fn pool_each_feature(&self) -> Option<u32> {
        match self {
            Storage::InMemory(_) => None,
            #[cfg(feature = "postgres")]
            Storage::Postgres(databases) => Some(databases.connections_each()),
            #[cfg(feature = "sqlite")]
            Storage::Sqlite(files) => Some(files.connections_each()),
        }
    }
}

pub struct Assembled {
    /// The feature's name, which labels what is measured of it, such as its outbox.
    pub named: &'static str,
    pub outbox: Option<Arc<dyn Outbox>>,
    /// The feature's routes, each admitting whom it says.
    pub routes: Routes,
    pub topics: Vec<Arc<dyn Topic>>,
    pub listeners: Vec<Arc<dyn Listener>>,
    pub settling: Vec<Arc<dyn Settling>>,
    pub chores: Vec<Arc<dyn Chore>>,
    /// The leases the feature's chores take, kept in the feature's own database.
    pub chore_leases: Arc<dyn ChoreLeases>,
}

impl Assembled {
    /// The feature's chores, with the leases they take.
    pub fn leased_chores(&self) -> LeasedChores {
        LeasedChores {
            leases: self.chore_leases.clone(),
            chores: self.chores.clone(),
        }
    }
}

pub async fn assemble<F: Feature>(
    storage: &Storage,
    context: &Context,
) -> Result<Assembled, Unprepared> {
    crate::assemble_adjusted::<F>(storage, context, |ports| ports).await
}

/// Assembles a feature as `assemble` does, its ports adjusted first as the instance was told.
pub async fn assemble_adjusted<F: Feature>(
    storage: &Storage,
    context: &Context,
    adjusted: impl FnOnce(F::Ports) -> F::Ports,
) -> Result<Assembled, Unprepared> {
    let ports = adjusted(crate::ports::<F>(storage, context).await?);
    let wired = F::wire(&ports, context).await?;

    Ok(Assembled {
        named: F::NAME,
        outbox: F::outbox(&ports),
        routes: wired.routes,
        topics: wired.topics,
        listeners: wired.listeners,
        settling: wired.settling,
        chores: wired.chores,
        chore_leases: F::chore_leases(&ports),
    })
}

pub async fn ports<F: Feature>(
    storage: &Storage,
    context: &Context,
) -> Result<F::Ports, Unprepared> {
    Ok(match storage {
        Storage::InMemory(snapshots) => F::in_memory(context, snapshots.as_ref()).await?,
        #[cfg(feature = "postgres")]
        Storage::Postgres(databases) => {
            let pool = databases.ready(F::NAME).await?;
            for schema in F::postgres_schema() {
                crate::postgres::lay_out(F::NAME, &pool, schema).await?;
            }

            F::on_postgres(pool, context).await?
        }
        #[cfg(feature = "sqlite")]
        Storage::Sqlite(files) => {
            let pool = files.ready(F::NAME).await?;
            for schema in F::sqlite_schema() {
                crate::sqlite::lay_out(F::NAME, &pool, schema).await?;
            }

            F::on_sqlite(pool, context).await?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_in_memory_a_feature_has_no_pool() {
        // given: storage kept in memory
        let storage = Storage::InMemory(None);

        // then: there is no pool to share out
        assert_eq!(storage.pool_each_feature(), None);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn in_files_each_features_pool_holds_five_connections() {
        // given: storage in files
        let storage = Storage::Sqlite(Arc::new(crate::sqlite::DataDirectory::at("unused")));

        // then: each feature's pool holds five connections
        assert_eq!(storage.pool_each_feature(), Some(5));
    }
}
