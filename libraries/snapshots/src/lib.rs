use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use thiserror::Error;
use tokio::sync::Notify;
use transactions::InMemoryTransactions;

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
    fn held(&self) -> Value;

    /// Takes back what `held` gave, in place of what the store holds.
    fn put_back(&self, held: Value) -> Result<(), Unreadable>;
}

/// Why a store could not read back what it was handed.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("{why}")]
pub struct Unreadable {
    pub why: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SnapshotError {
    #[error("the snapshot is written in format {found}, not in format {FORMAT}")]
    OtherFormat { found: u32 },
    #[error("{part} could not be read back: {why}")]
    Unreadable { part: String, why: String },
    #[error("a store has joined under {name} already")]
    NameTaken { name: String },
}

/// Every store kept in memory, gathered so that all of them can be taken at one moment and put back.
#[derive(Clone, Default)]
pub struct Snapshots {
    gathered: Arc<Gathered>,
}

#[derive(Default)]
struct Gathered {
    stores: Mutex<BTreeMap<String, Arc<dyn Snapshotted>>>,
    transactions: Mutex<Vec<InMemoryTransactions>>,
    committed: Notify,
}

impl Snapshots {
    pub fn new() -> Self {
        Self::default()
    }

    /// Transactions in memory whose commits wake `changed`, and which `taken` waits for.
    /// Every store joined writes in transactions handed out here.
    pub fn transactions(&self) -> InMemoryTransactions {
        let gathered = Arc::downgrade(&self.gathered);
        let transactions = InMemoryTransactions::new().observed_by(move || {
            if let Some(gathered) = gathered.upgrade() {
                gathered.committed.notify_one();
            }
        });
        self.gathered.transactions().push(transactions.clone());

        transactions
    }

    /// A store kept in memory joins under a name of its own.
    pub fn join(&self, name: &str, store: Arc<dyn Snapshotted>) -> Result<(), SnapshotError> {
        let mut stores = self.gathered.stores();
        if stores.contains_key(name) {
            return Err(SnapshotError::NameTaken {
                name: name.to_owned(),
            });
        }
        stores.insert(name.to_owned(), store);

        Ok(())
    }

    /// Waits until something kept may have changed since it was last waited for.
    /// A commit while nobody waits is not lost: the next wait ends at once.
    pub async fn changed(&self) {
        self.gathered.committed.notified().await;
    }

    /// What every store holds, taken while no transaction is open.
    pub async fn taken(&self) -> Snapshot {
        let transactions = self.gathered.transactions().clone();
        let mut pauses = Vec::with_capacity(transactions.len());
        for each in &transactions {
            pauses.push(each.paused().await);
        }
        let stores = self.gathered.stores().clone();
        let mut parts = BTreeMap::new();
        for (name, store) in stores {
            parts.insert(name, store.held());
        }

        Snapshot {
            format: FORMAT,
            parts,
        }
    }

    /// Puts what a snapshot holds back into the stores, before anything is asked of them.
    /// A part no store joined under is passed over, and a store the snapshot has no part for
    /// keeps what it holds.
    pub fn put_back(&self, snapshot: Snapshot) -> Result<(), SnapshotError> {
        if snapshot.format != FORMAT {
            return Err(SnapshotError::OtherFormat {
                found: snapshot.format,
            });
        }
        let stores = self.gathered.stores().clone();
        for (name, part) in snapshot.parts {
            if let Some(store) = stores.get(&name) {
                store
                    .put_back(part)
                    .map_err(|unreadable| SnapshotError::Unreadable {
                        part: name,
                        why: unreadable.why,
                    })?;
            }
        }

        Ok(())
    }
}

/// Bytes a store holds, such as an image or a scene's text, written as base64 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map(Self).map_err(D::Error::custom)
    }
}

/// What a store holds, written as JSON.
/// A store writes plain data it mirrored for the snapshot, which cannot fail to be written.
pub fn written(held: &impl Serialize) -> Value {
    serde_json::to_value(held).expect("what a store holds is mirrored as plain data")
}

/// What a store held, read back from the JSON `written` gave.
pub fn read<T: DeserializeOwned>(held: Value) -> Result<T, Unreadable> {
    serde_json::from_value(held).map_err(|error| Unreadable {
        why: error.to_string(),
    })
}

/// Transactions in memory, watched by `snapshots` if there are any, otherwise on their own.
pub fn transactions(snapshots: Option<&Snapshots>) -> InMemoryTransactions {
    snapshots.map_or_else(InMemoryTransactions::new, Snapshots::transactions)
}

/// `store` joins `snapshots` under `name` if there are any.
pub fn join(
    snapshots: Option<&Snapshots>,
    name: &str,
    store: Arc<dyn Snapshotted>,
) -> Result<(), SnapshotError> {
    match snapshots {
        Some(snapshots) => snapshots.join(name, store),
        None => Ok(()),
    }
}

impl Gathered {
    fn stores(&self) -> MutexGuard<'_, BTreeMap<String, Arc<dyn Snapshotted>>> {
        self.stores
            .lock()
            .expect("nothing panics holding the stores")
    }

    fn transactions(&self) -> MutexGuard<'_, Vec<InMemoryTransactions>> {
        self.transactions
            .lock()
            .expect("nothing panics holding the transactions")
    }
}

#[cfg(test)]
mod tests;
