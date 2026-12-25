use std::collections::{BTreeSet, HashMap};

use assets_core::{AssetId, Holder, Purpose, ReadingCopyLink, SceneLink};
use eventsourcing::AccountId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryAssetUses, Kept, Uses};

#[derive(Serialize, Deserialize)]
struct Written {
    purpose: WrittenPurpose,
    by: WrittenHolder,
    version: u64,
    assets: Vec<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    gone_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum WrittenPurpose {
    AccountPicture,
    SceneImage,
    ReadingCopyImage,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum WrittenHolder {
    Account(String),
    Scene(String),
    ReadingCopy(String),
}

/// Which assets each holder uses for each purpose, at which version,
/// and when a holder that uses nothing any more stopped.
impl Snapshotted for InMemoryAssetUses {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .uses
            .iter()
            .map(|((purpose, by), uses)| Written {
                purpose: WrittenPurpose::from(*purpose),
                by: WrittenHolder::from(by),
                version: uses.version,
                assets: uses.assets.iter().map(ToString::to_string).collect(),
                gone_at: uses.gone_at,
            })
            .collect();
        written.sort_by(|one, other| (&one.purpose, &one.by).cmp(&(&other.purpose, &other.by)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut uses = HashMap::new();
        for each in written {
            let assets = each
                .assets
                .iter()
                .map(|asset| {
                    asset.parse::<AssetId>().map_err(|invalid| Unreadable {
                        why: format!("{asset} names no asset in use: {invalid}"),
                    })
                })
                .collect::<Result<BTreeSet<AssetId>, Unreadable>>()?;
            uses.insert(
                (Purpose::from(each.purpose), Holder::from(each.by)),
                Uses {
                    version: each.version,
                    assets,
                    gone_at: each.gone_at,
                },
            );
        }
        *self.kept() = Kept { uses };

        Ok(())
    }
}

impl From<Purpose> for WrittenPurpose {
    fn from(purpose: Purpose) -> Self {
        match purpose {
            Purpose::AccountPicture => Self::AccountPicture,
            Purpose::SceneImage => Self::SceneImage,
            Purpose::ReadingCopyImage => Self::ReadingCopyImage,
        }
    }
}

impl From<WrittenPurpose> for Purpose {
    fn from(written: WrittenPurpose) -> Self {
        match written {
            WrittenPurpose::AccountPicture => Self::AccountPicture,
            WrittenPurpose::SceneImage => Self::SceneImage,
            WrittenPurpose::ReadingCopyImage => Self::ReadingCopyImage,
        }
    }
}

impl From<&Holder> for WrittenHolder {
    fn from(holder: &Holder) -> Self {
        match holder {
            Holder::Account(account) => Self::Account(account.to_string()),
            Holder::Scene(scene) => Self::Scene(scene.to_string()),
            Holder::ReadingCopy(reading_copy) => Self::ReadingCopy(reading_copy.to_string()),
        }
    }
}

impl From<WrittenHolder> for Holder {
    fn from(written: WrittenHolder) -> Self {
        match written {
            WrittenHolder::Account(account) => Self::Account(AccountId::from(account)),
            WrittenHolder::Scene(scene) => Self::Scene(SceneLink::from(scene.as_str())),
            WrittenHolder::ReadingCopy(reading_copy) => {
                Self::ReadingCopy(ReadingCopyLink::from(reading_copy.as_str()))
            }
        }
    }
}
