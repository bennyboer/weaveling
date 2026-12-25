use std::collections::BTreeMap;

use accounts_core::{
    AccountId, AccountName, AccountSummary, DeletionAskedBy, EmailAddress, InProject, Lock,
    LockKind, LockReason, PendingDeletion,
};
use eventsourcing::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{Holdings, InMemoryAccountCatalog, Listed};

#[derive(Serialize, Deserialize)]
struct Written {
    listed: Vec<WrittenSummary>,
    holdings: Vec<WrittenHolding>,
    disbanded: Vec<WrittenDisbanded>,
}

#[derive(Serialize, Deserialize)]
struct WrittenSummary {
    id: String,
    version: u64,
    name: String,
    email: String,
    verified: bool,
    operator: bool,
    #[serde(with = "time::serde::rfc3339")]
    signed_up_at: OffsetDateTime,
    locks: Vec<WrittenLock>,
    second_factor: bool,
    deletion: Option<WrittenDeletion>,
}

#[derive(Serialize, Deserialize)]
struct WrittenLock {
    kind: WrittenLockKind,
    reason: String,
    #[serde(with = "time::serde::rfc3339")]
    since: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenLockKind {
    Operator,
}

#[derive(Serialize, Deserialize)]
struct WrittenDeletion {
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
    asked_by: WrittenAskedBy,
}

#[derive(Serialize, Deserialize)]
enum WrittenAskedBy {
    Holder,
    Operator,
}

#[derive(Serialize, Deserialize)]
struct WrittenHolding {
    project: String,
    account: String,
    version: u64,
    held: Option<WrittenInProject>,
    #[serde(with = "time::serde::rfc3339::option")]
    gone_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
enum WrittenInProject {
    Owner,
    Member,
}

#[derive(Serialize, Deserialize)]
struct WrittenDisbanded {
    project: String,
    version: u64,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
}

/// Every account listed with its summary, what each account is in which project
/// at which version, and which projects were disbanded when.
impl Snapshotted for InMemoryAccountCatalog {
    fn held(&self) -> Value {
        let holdings = self.holdings.read().expect("account catalog lock poisoned");
        let disbanded = self
            .disbanded
            .read()
            .expect("account catalog lock poisoned");
        let written = Written {
            listed: self.read().values().map(WrittenSummary::from).collect(),
            holdings: holdings
                .iter()
                .map(
                    |((project, account), (version, held, gone_at))| WrittenHolding {
                        project: project.clone(),
                        account: account.clone(),
                        version: version.count(),
                        held: held.map(|held| match held {
                            InProject::Owner => WrittenInProject::Owner,
                            InProject::Member => WrittenInProject::Member,
                        }),
                        gone_at: *gone_at,
                    },
                )
                .collect(),
            disbanded: disbanded
                .iter()
                .map(|(project, (version, at))| WrittenDisbanded {
                    project: project.clone(),
                    version: version.count(),
                    at: *at,
                })
                .collect(),
        };

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut listed = Listed::new();
        for each in written.listed {
            let summary = each.summary()?;
            listed.insert(summary.id, summary);
        }
        let holdings: Holdings = written
            .holdings
            .into_iter()
            .map(|each| {
                (
                    (each.project, each.account),
                    (
                        Version::of(each.version),
                        each.held.map(|held| match held {
                            WrittenInProject::Owner => InProject::Owner,
                            WrittenInProject::Member => InProject::Member,
                        }),
                        each.gone_at,
                    ),
                )
            })
            .collect();
        let disbanded: BTreeMap<String, (Version, OffsetDateTime)> = written
            .disbanded
            .into_iter()
            .map(|each| (each.project, (Version::of(each.version), each.at)))
            .collect();
        *self.write() = listed;
        *self
            .holdings
            .write()
            .expect("account catalog lock poisoned") = holdings;
        *self
            .disbanded
            .write()
            .expect("account catalog lock poisoned") = disbanded;

        Ok(())
    }
}

impl From<&AccountSummary> for WrittenSummary {
    fn from(summary: &AccountSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            version: summary.version.count(),
            name: summary.name.as_str().to_owned(),
            email: summary.email.to_string(),
            verified: summary.verified,
            operator: summary.operator,
            signed_up_at: summary.signed_up_at,
            locks: summary
                .locks
                .iter()
                .map(|(kind, lock)| WrittenLock {
                    kind: match kind {
                        LockKind::Operator => WrittenLockKind::Operator,
                    },
                    reason: lock.reason.to_string(),
                    since: lock.since,
                })
                .collect(),
            second_factor: summary.second_factor,
            deletion: summary.deletion.map(|pending| WrittenDeletion {
                until: pending.until,
                asked_by: match pending.asked_by {
                    DeletionAskedBy::Holder => WrittenAskedBy::Holder,
                    DeletionAskedBy::Operator => WrittenAskedBy::Operator,
                },
            }),
        }
    }
}

impl WrittenSummary {
    fn summary(self) -> Result<AccountSummary, Unreadable> {
        let id: AccountId = self.id.parse().map_err(|invalid| Unreadable {
            why: format!("{} names no account: {invalid}", self.id),
        })?;
        let name = AccountName::new(&self.name).map_err(|unfit| Unreadable {
            why: format!("the name of {} is unfit: {unfit}", self.id),
        })?;
        let email = EmailAddress::new(&self.email).map_err(|invalid| Unreadable {
            why: format!("the address of {} is invalid: {invalid}", self.id),
        })?;
        let mut locks = BTreeMap::new();
        for lock in self.locks {
            let reason = LockReason::new(&lock.reason).map_err(|unfit| Unreadable {
                why: format!("a lock on {} gives an unfit reason: {unfit}", self.id),
            })?;
            let kind = match lock.kind {
                WrittenLockKind::Operator => LockKind::Operator,
            };
            locks.insert(
                kind,
                Lock {
                    reason,
                    since: lock.since,
                },
            );
        }

        Ok(AccountSummary {
            id,
            version: Version::of(self.version),
            name,
            email,
            verified: self.verified,
            operator: self.operator,
            signed_up_at: self.signed_up_at,
            locks,
            second_factor: self.second_factor,
            deletion: self.deletion.map(|pending| PendingDeletion {
                until: pending.until,
                asked_by: match pending.asked_by {
                    WrittenAskedBy::Holder => DeletionAskedBy::Holder,
                    WrittenAskedBy::Operator => DeletionAskedBy::Operator,
                },
            }),
        })
    }
}
