use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// The shape a snapshot is written in. A snapshot of another shape is not put back,
/// so a demo built anew starts empty rather than from what it cannot read.
pub const FORMAT: u32 = 1;

/// What every store kept in memory held at one moment, each under the name it joined with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub format: u32,
    pub parts: BTreeMap<String, Value>,
}

/// A store kept in memory that can give what it holds and take it back.
pub trait Snapshotted: Send + Sync {
    /// Everything the store holds.
    fn held(&self) -> Result<Value, SnapshotError>;

    /// Takes back what `held` gave, in place of what the store holds.
    fn put_back(&self, held: Value) -> Result<(), SnapshotError>;
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SnapshotError {
    #[error("the snapshot is written in format {found}, not in format {FORMAT}")]
    OtherFormat { found: u32 },
    #[error("{part} could not be read back: {why}")]
    Unreadable { part: String, why: String },
}

/// Every store kept in memory, gathered so that all of them can be taken at one moment and put back.
#[derive(Clone, Default)]
pub struct Snapshots;

impl Snapshots {
    pub fn new() -> Self {
        Self
    }

    /// A store kept in memory joins under a name of its own.
    pub fn join(&self, _name: &str, _store: Arc<dyn Snapshotted>) {
        // TODO: remember the store under its name
    }

    /// Waits until something kept may have changed since it was last waited for.
    pub async fn changed(&self) {
        // TODO: wake on each commit of a transaction in memory
        std::future::pending::<()>().await;
    }

    /// What every store holds, taken while no transaction is open.
    pub async fn taken(&self) -> Result<Snapshot, SnapshotError> {
        // TODO: hold every transaction in memory, and take each store joined
        Ok(Snapshot {
            format: FORMAT,
            parts: BTreeMap::new(),
        })
    }

    /// Puts what a snapshot holds back into the stores, before anything is asked of them.
    pub fn put_back(&self, snapshot: Snapshot) -> Result<(), SnapshotError> {
        if snapshot.format != FORMAT {
            return Err(SnapshotError::OtherFormat {
                found: snapshot.format,
            });
        }
        // TODO: hand each part to the store joined under its name

        Ok(())
    }
}

#[cfg(test)]
mod tests;
