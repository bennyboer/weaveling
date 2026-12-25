use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryAccountLimits, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    account: String,
    most: u64,
}

/// The most each account given a limit of its own may store.
impl Snapshotted for InMemoryAccountLimits {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .iter()
            .map(|(account, most)| Written {
                account: account.clone(),
                most: *most,
            })
            .collect();
        written.sort_by(|one, other| one.account.cmp(&other.account));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let kept: Kept = written
            .into_iter()
            .map(|each| (each.account, each.most))
            .collect();
        *self.kept() = kept;

        Ok(())
    }
}
