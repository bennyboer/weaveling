use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use eventsourcing::AccountId;
use thiserror::Error;
use time::OffsetDateTime;

/// The project a thing in the trash belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProjectLink(String);

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for ProjectLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for ProjectLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

/// What kind of thing lies in a project's trash, which tells which feature it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Scene,
    Idea,
    Comment,
}

impl Kind {
    /// The kind as the messages and the API name it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scene => "scene",
            Self::Idea => "idea",
            Self::Comment => "comment",
        }
    }

    /// The kind of the name given, if it names one.
    pub fn named(named: &str) -> Option<Self> {
        match named {
            "scene" => Some(Self::Scene),
            "idea" => Some(Self::Idea),
            "comment" => Some(Self::Comment),
            _ => None,
        }
    }
}

/// A scene, an idea or a comment in a project's trash, as the list keeps it: what it was called when it was deleted,
/// the account that deleted it if an account did, when it was deleted, and until when it can be restored.
/// A private thing is listed only to whoever deleted it. It also tells how many things went into the trash with it,
/// and where it lay, if that is worth telling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub kind: Kind,
    pub id: String,
    pub project: ProjectLink,
    pub title: String,
    pub deleted_by: Option<AccountId>,
    pub trashed_at: OffsetDateTime,
    pub until: OffsetDateTime,
    pub private: bool,
    pub taken_along: u32,
    pub within: Option<Within>,
}

/// Where a thing in the trash lay: another thing, by its kind and id, as the feature it belongs to names them.
/// A comment lay in the reading copy it was given on, a reply in the comment it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Within {
    pub kind: String,
    pub id: String,
}

/// Where a page of a project's trash starts: right after the thing deleted at this moment, of this kind and with this id.
/// The list is ordered by when each thing was deleted, the newest first, then by kind and id.
/// It is written as one word for the API, the moment in microseconds, the kind and the id, each after a colon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct After {
    pub trashed_at: OffsetDateTime,
    pub kind: Kind,
    pub id: String,
}

impl After {
    /// The start of the page that follows this thing.
    pub fn of(listed: &Listed) -> Self {
        Self {
            trashed_at: listed.trashed_at,
            kind: listed.kind,
            id: listed.id.clone(),
        }
    }
}

impl Display for After {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}",
            clock::in_microseconds(self.trashed_at),
            self.kind.as_str(),
            self.id
        )
    }
}

#[derive(Debug, Error)]
#[error("{0} names no place in a trash to start a page after")]
pub struct AfterInvalid(String);

impl FromStr for After {
    type Err = AfterInvalid;

    fn from_str(written: &str) -> Result<Self, Self::Err> {
        let invalid = || AfterInvalid(written.to_owned());
        let mut parts = written.splitn(3, ':');
        let trashed_at = parts
            .next()
            .and_then(|moment| moment.parse().ok())
            .and_then(clock::from_microseconds)
            .ok_or_else(invalid)?;
        let kind = parts.next().and_then(Kind::named).ok_or_else(invalid)?;
        let id = parts
            .next()
            .filter(|id| !id.is_empty())
            .ok_or_else(invalid)?;

        Ok(Self {
            trashed_at,
            kind,
            id: id.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_page_starts_reads_back_as_it_was_written() {
        // given: the start after an idea
        let after = After {
            trashed_at: clock::at(1_700_000_000),
            kind: Kind::Idea,
            id: "idea:1".to_owned(),
        };

        // when: it is written and read back
        let read: After = after.to_string().parse().expect("it reads what it wrote");

        // then: it is the same
        assert_eq!(read, after);
    }

    #[test]
    fn a_start_with_no_moment_kind_or_id_is_invalid() {
        // expect: each part missing or wrong is refused
        for written in [
            "",
            "x:idea:idea_1",
            "1000:board:idea_1",
            "1000:idea",
            "1000:idea:",
        ] {
            assert!(written.parse::<After>().is_err(), "{written}");
        }
    }
}
