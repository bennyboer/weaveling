use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// What a link lets whoever follows it read and comment on: for now a reading copy.
/// Written as its kind and its id, `reading_copy:{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum SubjectDTO {
    ReadingCopy(String),
}

/// A subject whose kind is not known, or that names nothing; it holds what was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSubject(pub String);

/// A link to a subject, as owners and authors of its project find it listed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LinkDTO {
    pub id: String,
    /// What the link is for, in the words of whoever made it, so links are told apart.
    pub purpose: String,
    /// The token the link's address ends with, kept so it can be copied again; none once it is withdrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// How many joined through it.
    pub joined: u32,
    /// How many may join through it at most; none where anyone with it may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
    pub asks_password: bool,
    /// When it was made, in RFC 3339.
    pub made_at: String,
    /// When it was withdrawn, in RFC 3339; none while it works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn_at: Option<String>,
}

/// A new link to a subject.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MakeLinkRequest {
    pub subject: SubjectDTO,
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
    /// The password whoever follows the link is asked for; none where it asks none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// The subject whose links are listed, as `?subject=` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LinksOnQuery {
    pub subject: SubjectDTO,
}

impl fmt::Display for SubjectDTO {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadingCopy(id) => write!(f, "reading_copy:{id}"),
        }
    }
}

impl FromStr for SubjectDTO {
    type Err = UnknownSubject;

    fn from_str(written: &str) -> Result<Self, UnknownSubject> {
        match written.split_once(':') {
            Some(("reading_copy", id)) if !id.is_empty() => Ok(Self::ReadingCopy(id.to_owned())),
            _ => Err(UnknownSubject(written.to_owned())),
        }
    }
}

impl TryFrom<String> for SubjectDTO {
    type Error = UnknownSubject;

    fn try_from(written: String) -> Result<Self, UnknownSubject> {
        written.parse()
    }
}

impl From<SubjectDTO> for String {
    fn from(subject: SubjectDTO) -> Self {
        subject.to_string()
    }
}

impl fmt::Display for UnknownSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} names no subject", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_reads_back_as_it_was_written_and_nothing_else_is_one() {
        // expect: a reading copy reads back as written
        let copy = SubjectDTO::ReadingCopy("copy_1".to_owned());
        assert_eq!(copy.to_string().parse(), Ok(copy));
        // and: an unknown kind, or none at all, is no subject
        for written in ["feedback:feedback_1", "reading_copy:", "copy_1"] {
            assert_eq!(
                written.parse::<SubjectDTO>(),
                Err(UnknownSubject(written.to_owned()))
            );
        }
    }
}
