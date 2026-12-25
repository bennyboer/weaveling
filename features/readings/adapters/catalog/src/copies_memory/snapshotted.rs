use std::collections::BTreeMap;

use eventsourcing::{AccountId, Agent, GuestId};
use readings_core::{
    Extent, ProjectLink, ReadingCopyId, ReadingCopyName, ReadingCopySummary, Times,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::InMemoryReadingCopyCatalog;

#[derive(Serialize, Deserialize)]
struct Written {
    copy: String,
    project: String,
    name: String,
    made_by: WrittenAgent,
    #[serde(with = "time::serde::rfc3339")]
    made_at: OffsetDateTime,
    extent: WrittenExtent,
    #[serde(with = "time::serde::rfc3339::option")]
    open_until: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    deleted_on: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenAgent {
    Local,
    System,
    Account(String),
    Guest(String),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenExtent {
    Book,
    Sections(u32),
    Scenes(u32),
}

/// Every reading copy listed: its project, name, who made it and when, what it holds,
/// and until when it is open and kept.
impl Snapshotted for InMemoryReadingCopyCatalog {
    fn held(&self) -> Value {
        let written: Vec<Written> = self.read().values().map(written_summary).collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut copies = BTreeMap::new();
        for each in written {
            let summary = read_summary(each)?;
            copies.insert(summary.copy, summary);
        }
        *self.write() = copies;

        Ok(())
    }
}

fn written_summary(summary: &ReadingCopySummary) -> Written {
    Written {
        copy: summary.copy.to_string(),
        project: summary.project.to_string(),
        name: summary.name.as_str().to_owned(),
        made_by: match &summary.made_by {
            Agent::Local => WrittenAgent::Local,
            Agent::System => WrittenAgent::System,
            Agent::Account(account) => WrittenAgent::Account(account.as_str().to_owned()),
            Agent::Guest(guest) => WrittenAgent::Guest(guest.as_str().to_owned()),
        },
        made_at: summary.made_at,
        extent: match summary.extent {
            Extent::Book => WrittenExtent::Book,
            Extent::Sections(count) => WrittenExtent::Sections(count),
            Extent::Scenes(count) => WrittenExtent::Scenes(count),
        },
        open_until: summary.times.open_until,
        deleted_on: summary.times.deleted_on,
    }
}

fn read_summary(written: Written) -> Result<ReadingCopySummary, Unreadable> {
    Ok(ReadingCopySummary {
        copy: written
            .copy
            .parse::<ReadingCopyId>()
            .map_err(|invalid| Unreadable {
                why: format!("{} is no reading copy: {invalid}", written.copy),
            })?,
        project: ProjectLink::from(written.project),
        name: ReadingCopyName::new(&written.name).map_err(|_| Unreadable {
            why: format!("{:?} is no reading copy's name", written.name),
        })?,
        made_by: match written.made_by {
            WrittenAgent::Local => Agent::Local,
            WrittenAgent::System => Agent::System,
            WrittenAgent::Account(account) => Agent::Account(AccountId::from(account)),
            WrittenAgent::Guest(guest) => Agent::Guest(GuestId::from(guest)),
        },
        made_at: written.made_at,
        extent: match written.extent {
            WrittenExtent::Book => Extent::Book,
            WrittenExtent::Sections(count) => Extent::Sections(count),
            WrittenExtent::Scenes(count) => Extent::Scenes(count),
        },
        times: Times {
            open_until: written.open_until,
            deleted_on: written.deleted_on,
        },
    })
}
