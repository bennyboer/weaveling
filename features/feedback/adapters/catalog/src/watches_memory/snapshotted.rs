use std::collections::HashSet;

use eventsourcing::AccountId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::InMemoryWatchCatalog;
use crate::written::{self, WrittenSubject};

#[derive(Serialize, Deserialize)]
struct Written {
    account: String,
    subject: WrittenSubject,
}

/// Which account watches which subject.
impl Snapshotted for InMemoryWatchCatalog {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .iter()
            .map(|(account, subject)| Written {
                account: account.as_str().to_owned(),
                subject: written::written_subject(subject),
            })
            .collect();
        written.sort_by(|one, other| {
            (&one.account, &one.subject).cmp(&(&other.account, &other.subject))
        });

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let watches = written
            .into_iter()
            .map(|each| {
                Ok((
                    AccountId::from(each.account),
                    written::read_subject(each.subject)?,
                ))
            })
            .collect::<Result<HashSet<_>, Unreadable>>()?;
        *self.write() = watches;

        Ok(())
    }
}
