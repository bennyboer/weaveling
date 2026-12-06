use std::fmt::{self, Display, Formatter};

use time::OffsetDateTime;

/// A project, as the projects feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProjectLink(String);

impl Subject {
    /// The subject written as its kind and its id, `kind:id`, as what is published names it.
    pub fn written(&self) -> String {
        match self {
            Self::ReadingCopy(copy) => format!("reading_copy:{copy}"),
        }
    }
}

/// A reading copy, as the readings feature names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReadingCopyLink(String);

/// What a link lets whoever follows it read and comment on: for now a reading copy.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Subject {
    ReadingCopy(ReadingCopyLink),
}

/// What the guests feature knows of a subject from the feature it belongs to:
/// the project it is of, and until when it is open, none for no end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownSubject {
    pub project: ProjectLink,
    pub open_until: Option<OffsetDateTime>,
}

impl KnownSubject {
    /// Whether it may still be read and commented on at that time.
    pub fn is_open_at(&self, at: OffsetDateTime) -> bool {
        self.open_until.is_none_or(|until| at < until)
    }
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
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

impl ReadingCopyLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ReadingCopyLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ReadingCopyLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}
