use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use members_contract::MembersEventDTO;
use projects_contract::ProjectEventDTO;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use quotation::QuotationMarks;

use crate::working_copy::{Awaited, Heard, Told, Versioned};
use live_contract::FrameDTO;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProjectId(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub version: Version,
    pub name: String,
    pub updated_at: OffsetDateTime,
    pub trashed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectDetails {
    pub language: Option<String>,
    pub quotation: Option<QuotationMarks>,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribedProject {
    pub version: Version,
    pub name: String,
    pub details: ProjectDetails,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashedProject {
    pub id: ProjectId,
    pub version: Version,
    pub name: String,
    pub until: OffsetDateTime,
    pub restored: bool,
}

/// Returns what the project list must contain after a change to one project, as reported by the server.
/// A new reading of the list is used only once it contains this.
pub fn awaited_in_the_list(told: &FrameDTO) -> Option<Awaited<ProjectId>> {
    let id = ProjectId::from(told.of.clone()?);
    let event = serde_json::from_value::<ProjectEventDTO>(told.event.clone()).ok()?;

    Some(match event {
        ProjectEventDTO::Trashed { .. } | ProjectEventDTO::Deleted => Awaited::Gone(id),
        _ => Awaited::Held {
            id,
            at_least: told.version,
        },
    })
}

/// Returns what the trash must contain after a change to one project, as reported by the server.
/// A new reading of the trash is used only once it contains this.
/// Only changes that move the project into or out of the trash return something.
pub fn awaited_in_the_trash(told: &FrameDTO) -> Option<Awaited<ProjectId>> {
    let id = ProjectId::from(told.of.clone()?);

    match serde_json::from_value::<ProjectEventDTO>(told.event.clone()).ok()? {
        ProjectEventDTO::Trashed { .. } => Some(Awaited::Held { id, at_least: 0 }),
        ProjectEventDTO::Restored | ProjectEventDTO::Deleted => Some(Awaited::Gone(id)),
        _ => None,
    }
}

impl DescribedProject {
    pub fn trashed_by(&self, told: &FrameDTO) -> bool {
        told.version > self.version.0
            && matches!(
                serde_json::from_value::<ProjectEventDTO>(told.event.clone()),
                Ok(ProjectEventDTO::Trashed { .. })
            )
    }

    pub fn taken_in(mut self, told: FrameDTO) -> Option<Self> {
        if told.version <= self.version.0 {
            return Some(self);
        }
        if told.version != self.version.0 + 1 {
            return None;
        }
        match serde_json::from_value::<ProjectEventDTO>(told.event).ok()? {
            ProjectEventDTO::Renamed { name } => self.name = name,
            ProjectEventDTO::DetailsChanged {
                language,
                quotation,
                description,
            } => {
                self.details = ProjectDetails {
                    language,
                    quotation: quotation.as_deref().and_then(QuotationMarks::named),
                    description,
                }
            }
            ProjectEventDTO::QuotationChanged { quotation } => {
                self.details.quotation = QuotationMarks::named(&quotation)
            }
            ProjectEventDTO::Started { .. }
            | ProjectEventDTO::Trashed { .. }
            | ProjectEventDTO::Restored
            | ProjectEventDTO::Deleted => return None,
        }
        self.version = Version::from(told.version);

        Some(self)
    }
}

impl ProjectDetails {
    pub fn quotation_marks(&self) -> QuotationMarks {
        self.quotation
            .unwrap_or_else(|| QuotationMarks::of_language(self.language.as_deref()))
    }
}

/// What an event does to one project in the list, held or not: a start is the project at its first
/// version, a rename or a change of details changes the project held and says when, and a trashing
/// or a deletion takes it out of the list.
pub fn changed_by(
    held: Option<&Project>,
    heard: Heard<ProjectId, ProjectEventDTO>,
) -> Option<Told<Project>> {
    let version = Version::from(heard.version);
    let at = heard
        .at
        .as_deref()
        .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok());
    let Some(held) = held else {
        return match heard.event {
            ProjectEventDTO::Started { name } if heard.version == 1 => {
                Some(Told::Changed(Project {
                    id: heard.of,
                    version,
                    name,
                    updated_at: at?,
                    trashed: false,
                }))
            }
            ProjectEventDTO::Trashed { .. } | ProjectEventDTO::Deleted => Some(Told::Gone),
            _ => None,
        };
    };
    let mut next = held.clone();
    match heard.event {
        ProjectEventDTO::Renamed { name } => next.name = name,
        ProjectEventDTO::DetailsChanged { .. } | ProjectEventDTO::QuotationChanged { .. } => {}
        ProjectEventDTO::Trashed { .. } | ProjectEventDTO::Deleted => return Some(Told::Gone),
        ProjectEventDTO::Started { .. } | ProjectEventDTO::Restored => return None,
    }
    next.version = version;
    next.updated_at = at?;

    Some(Told::Changed(next))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Membership {
    Begun(ProjectId),
    Ended(ProjectId),
}

const FIRST_WAIT: Duration = Duration::from_millis(100);
const LONGEST_WAIT: Duration = Duration::from_secs(1);
const GIVEN_UP_AFTER: Duration = Duration::from_secs(10);

pub fn membership_in(frame: FrameDTO) -> Option<Membership> {
    let project = ProjectId::from(frame.of?);

    match serde_json::from_value::<MembersEventDTO>(frame.event).ok()? {
        MembersEventDTO::Founded { .. } | MembersEventDTO::Joined { .. } => {
            Some(Membership::Begun(project))
        }
        MembersEventDTO::Left { .. } | MembersEventDTO::Removed { .. } => {
            Some(Membership::Ended(project))
        }
        MembersEventDTO::RoleChanged { .. }
        | MembersEventDTO::Disbanded
        | MembersEventDTO::Abandoned => None,
    }
}

pub fn next_wait(waited: Duration) -> Option<Duration> {
    (waited < GIVEN_UP_AFTER).then(|| waited.clamp(FIRST_WAIT, LONGEST_WAIT))
}

impl Version {
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl Versioned for Project {
    fn version(&self) -> u64 {
        self.version.0
    }
}

impl Versioned for DescribedProject {
    fn version(&self) -> u64 {
        self.version.0
    }
}

impl Versioned for TrashedProject {
    fn version(&self) -> u64 {
        self.version.0
    }
}

impl From<String> for ProjectId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<u64> for Version {
    fn from(counted: u64) -> Self {
        Self(counted)
    }
}

impl From<Version> for u64 {
    fn from(version: Version) -> Self {
        version.0
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Display for ProjectId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}
