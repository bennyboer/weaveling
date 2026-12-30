mod list_rebuild;
mod measuring;
mod memory;
mod rebuild;
mod rebuild_request;
mod restated;
mod runs;
#[cfg(test)]
mod suite;
mod walking;
#[cfg(test)]
mod walking_tests;

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use list_rebuild::{CHANGED, ListRebuildDTO, Standing, StartedBy, list_rebuild_in};
pub use measuring::{REBUILD_ABOUT, REBUILD_DONE, REBUILD_FINE, REBUILD_RUNNING, REBUILD_WAITING};
pub use memory::InMemoryRebuildRuns;
pub use rebuild::{Failed, Rebuild, RestatedCopy};
pub use rebuild_request::{
    REQUESTED, RebuildRequestDTO, StartRequestedRebuildsListener, rebuild_request_in,
};
pub use restated::FinishRestatedCopiesListener;
pub use runs::{MOST_FAILED_TOLD, RebuildRuns, Run, RunsError};
pub use walking::{
    IDS_EACH_STEP, LOOKED_AT_EVERY, RebuildLists, RebuildStores, WALKED_FOR_AT_MOST,
};

#[cfg(feature = "postgres")]
pub use postgres::PostgresRebuildRuns;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteRebuildRuns;

/// How the changes of a run are kept beside it, to keep a run only if nobody changed it since.
#[cfg(any(feature = "postgres", feature = "sqlite"))]
fn changes_column(changes: u64) -> i64 {
    i64::try_from(changes).unwrap_or(i64::MAX)
}
