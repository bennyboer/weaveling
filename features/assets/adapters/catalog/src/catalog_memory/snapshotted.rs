use std::collections::HashMap;

use assets_core::{AssetId, AssetSummary, Format, Owner, ProjectLink};
use eventsourcing::AccountId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryAssetCatalog, Kept, Named};

#[derive(Serialize, Deserialize)]
struct Written {
    summaries: Vec<WrittenSummary>,
    people: Vec<WrittenPerson>,
    project_searches: Vec<WrittenProjectSearch>,
}

#[derive(Serialize, Deserialize)]
struct WrittenSummary {
    id: String,
    owner: WrittenOwner,
    uploader: Option<String>,
    format: WrittenFormat,
    width: u32,
    height: u32,
    original_size: u64,
    total_size: u64,
    #[serde(with = "time::serde::rfc3339")]
    uploaded_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenOwner {
    Project(String),
    Account(String),
}

#[derive(Serialize, Deserialize)]
enum WrittenFormat {
    Jpeg,
    Png,
    Gif,
    Webp,
}

#[derive(Serialize, Deserialize)]
struct WrittenPerson {
    account: String,
    version: u64,
    name: Option<String>,
    email: Option<String>,
    searched: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    gone_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
struct WrittenProjectSearch {
    project: String,
    searched: String,
}

/// Every asset's summary, the people heard of with their names and when they were forgotten,
/// and the text each project is searched by.
impl Snapshotted for InMemoryAssetCatalog {
    fn held(&self) -> Value {
        let kept = self.kept();
        let mut written = Written {
            summaries: kept.summaries.values().map(WrittenSummary::from).collect(),
            people: kept
                .people
                .iter()
                .map(|(account, named)| WrittenPerson {
                    account: account.clone(),
                    version: named.version,
                    name: named.name.clone(),
                    email: named.email.clone(),
                    searched: named.searched.clone(),
                    gone_at: named.gone_at,
                })
                .collect(),
            project_searches: kept
                .project_searches
                .iter()
                .map(|(project, searched)| WrittenProjectSearch {
                    project: project.clone(),
                    searched: searched.clone(),
                })
                .collect(),
        };
        written
            .summaries
            .sort_by(|one, other| one.id.cmp(&other.id));
        written
            .people
            .sort_by(|one, other| one.account.cmp(&other.account));
        written
            .project_searches
            .sort_by(|one, other| one.project.cmp(&other.project));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut summaries = HashMap::new();
        for each in written.summaries {
            let summary = each.summary()?;
            summaries.insert(summary.id, summary);
        }
        let people = written
            .people
            .into_iter()
            .map(|each| {
                (
                    each.account,
                    Named {
                        version: each.version,
                        name: each.name,
                        email: each.email,
                        searched: each.searched,
                        gone_at: each.gone_at,
                    },
                )
            })
            .collect();
        let project_searches = written
            .project_searches
            .into_iter()
            .map(|each| (each.project, each.searched))
            .collect();
        *self.kept() = Kept {
            summaries,
            people,
            project_searches,
        };

        Ok(())
    }
}

impl From<&AssetSummary> for WrittenSummary {
    fn from(summary: &AssetSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            owner: match &summary.owner {
                Owner::Project(project) => WrittenOwner::Project(project.to_string()),
                Owner::Account(account) => WrittenOwner::Account(account.to_string()),
            },
            uploader: summary.uploader.as_ref().map(ToString::to_string),
            format: match summary.format {
                Format::Jpeg => WrittenFormat::Jpeg,
                Format::Png => WrittenFormat::Png,
                Format::Gif => WrittenFormat::Gif,
                Format::Webp => WrittenFormat::Webp,
            },
            width: summary.width,
            height: summary.height,
            original_size: summary.original_size,
            total_size: summary.total_size,
            uploaded_at: summary.uploaded_at,
        }
    }
}

impl WrittenSummary {
    fn summary(self) -> Result<AssetSummary, Unreadable> {
        let id: AssetId = self.id.parse().map_err(|invalid| Unreadable {
            why: format!("{} names no asset: {invalid}", self.id),
        })?;

        Ok(AssetSummary {
            id,
            owner: match self.owner {
                WrittenOwner::Project(project) => {
                    Owner::Project(ProjectLink::from(project.as_str()))
                }
                WrittenOwner::Account(account) => Owner::Account(AccountId::from(account)),
            },
            uploader: self.uploader.map(AccountId::from),
            format: match self.format {
                WrittenFormat::Jpeg => Format::Jpeg,
                WrittenFormat::Png => Format::Png,
                WrittenFormat::Gif => Format::Gif,
                WrittenFormat::Webp => Format::Webp,
            },
            width: self.width,
            height: self.height,
            original_size: self.original_size,
            total_size: self.total_size,
            uploaded_at: self.uploaded_at,
        })
    }
}
