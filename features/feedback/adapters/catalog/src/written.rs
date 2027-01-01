//! The forms the stores kept in memory write into snapshots, where several of them write the same thing.

use std::str::FromStr;

use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::{CatalogError, FeedbackId, ReadingCopyLink, Subject, Visibility};
use serde::{Deserialize, Serialize};
use snapshots::Unreadable;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WrittenAgent {
    Local,
    System,
    Account(String),
    Guest(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WrittenSubject {
    ReadingCopy(String),
    Feedback(String),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WrittenVisibility {
    Members,
    Readers,
}

pub(crate) fn written_agent(agent: &Agent) -> WrittenAgent {
    match agent {
        Agent::Local => WrittenAgent::Local,
        Agent::System => WrittenAgent::System,
        Agent::Account(account) => WrittenAgent::Account(account.as_str().to_owned()),
        Agent::Guest(guest) => WrittenAgent::Guest(guest.as_str().to_owned()),
    }
}

pub(crate) fn read_agent(written: WrittenAgent) -> Agent {
    match written {
        WrittenAgent::Local => Agent::Local,
        WrittenAgent::System => Agent::System,
        WrittenAgent::Account(account) => Agent::Account(AccountId::from(account)),
        WrittenAgent::Guest(guest) => Agent::Guest(GuestId::from(guest)),
    }
}

pub(crate) fn written_subject(subject: &Subject) -> WrittenSubject {
    match subject {
        Subject::ReadingCopy(copy) => WrittenSubject::ReadingCopy(copy.to_string()),
        Subject::Feedback(piece) => WrittenSubject::Feedback(piece.to_string()),
    }
}

pub(crate) fn read_subject(written: WrittenSubject) -> Result<Subject, Unreadable> {
    match written {
        WrittenSubject::ReadingCopy(copy) => Ok(Subject::ReadingCopy(ReadingCopyLink::from(copy))),
        WrittenSubject::Feedback(piece) => Ok(Subject::Feedback(read_feedback_id(&piece)?)),
    }
}

pub(crate) fn written_visibility(visibility: Visibility) -> WrittenVisibility {
    match visibility {
        Visibility::Members => WrittenVisibility::Members,
        Visibility::Readers => WrittenVisibility::Readers,
    }
}

pub(crate) fn read_visibility(written: WrittenVisibility) -> Visibility {
    match written {
        WrittenVisibility::Members => Visibility::Members,
        WrittenVisibility::Readers => Visibility::Readers,
    }
}

pub(crate) fn read_feedback_id(written: &str) -> Result<FeedbackId, Unreadable> {
    FeedbackId::from_str(written).map_err(|invalid| Unreadable {
        why: format!("{written} is no piece of feedback: {invalid}"),
    })
}

/// What the catalog's own forms could not read back, as a snapshot names it.
pub(crate) fn unreadable(failure: CatalogError) -> Unreadable {
    match failure {
        CatalogError::Backend(why) => Unreadable {
            why: why.to_string(),
        },
    }
}
