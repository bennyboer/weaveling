use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// An invitation issued, and one withdrawn, published for whoever needs to hear of it.
pub const ISSUED: &str = "guest-invitation.issued";
pub const WITHDRAWN: &str = "guest-invitation.withdrawn";
pub const DELETED: &str = "guest-invitation.deleted";
pub const EVERY_GUEST_INVITATION: &str = "guest-invitation.#";

/// What happened to an invitation, as it is published. Neither the token its link ends with nor its password goes out:
/// both stay with the invitation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum GuestInvitationEventDTO {
    #[serde(rename = "ISSUED")]
    Issued {
        subject: SubjectDTO,
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
        asks_password: bool,
    },
    #[serde(rename = "WITHDRAWN")]
    Withdrawn,
    /// Deleted with what it invited to.
    #[serde(rename = "DELETED")]
    Deleted,
}

/// What an invitation lets guests read and comment on: for now a reading copy.
/// Written as its kind and its id, `reading_copy:{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum SubjectDTO {
    ReadingCopy(String),
}

/// A subject whose kind is not known, or that names nothing; it holds what was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSubject(pub String);

/// An invitation for guests to a subject, as owners and authors of its project find it listed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestInvitationDTO {
    pub id: String,
    /// What the invitation is for, in the words of whoever issued it, so invitations are told apart.
    pub purpose: String,
    /// The token its link ends with, kept so the link can be copied again; none once it is withdrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// How many joined through it.
    pub joined: u32,
    /// How many may join through it at most; none where anyone with it may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
    pub asks_password: bool,
    /// When it was made, in RFC 3339.
    pub issued_at: String,
    /// When it was withdrawn, in RFC 3339; none while it works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn_at: Option<String>,
}

/// A new invitation for guests to a subject.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MakeGuestInvitationRequest {
    pub subject: SubjectDTO,
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
    /// The password whoever follows its link is asked for; none where it asks none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// The subject whose invitations are listed, as `?subject=` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitationsOnQuery {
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

/// The kinds of problem the guests feature answers with, each worded by the client.
pub mod refused {
    pub const PURPOSE_BLANK: &str = "guests-purpose-blank";
    pub const PURPOSE_TOO_LONG: &str = "guests-purpose-too-long";
    pub const PURPOSE_CONTROL_CHARACTER: &str = "guests-purpose-control-character";
    pub const PASSWORD_BLANK: &str = "guests-password-blank";
    pub const PASSWORD_TOO_LONG: &str = "guests-password-too-long";
    pub const NOBODY_MAY_JOIN: &str = "guests-nobody-may-join";
    pub const SUBJECT_CLOSED: &str = "guests-subject-closed";
    pub const INVITATIONS_FOR_AUTHORS: &str = "guests-invitations-for-authors";

    /// Every kind, so the client is sure to word each one.
    pub const EVERY: [&str; 8] = [
        PURPOSE_BLANK,
        PURPOSE_TOO_LONG,
        PURPOSE_CONTROL_CHARACTER,
        PASSWORD_BLANK,
        PASSWORD_TOO_LONG,
        NOBODY_MAY_JOIN,
        SUBJECT_CLOSED,
        INVITATIONS_FOR_AUTHORS,
    ];
}
