use std::fmt::{self, Display, Formatter};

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
}

impl Kind {
    /// The kind as the messages and the API name it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scene => "scene",
            Self::Idea => "idea",
        }
    }

    /// The kind of the name given, if it names one.
    pub fn named(named: &str) -> Option<Self> {
        match named {
            "scene" => Some(Self::Scene),
            "idea" => Some(Self::Idea),
            _ => None,
        }
    }
}

/// A scene or an idea in a project's trash, as the list keeps it: what it was called when it was deleted,
/// the account that deleted it if an account did, when it was deleted, and until when it can be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub kind: Kind,
    pub id: String,
    pub project: ProjectLink,
    pub title: String,
    pub deleted_by: Option<String>,
    pub trashed_at: OffsetDateTime,
    pub until: OffsetDateTime,
}
