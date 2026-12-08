use time::OffsetDateTime;

use crate::feedback::model::FeedbackId;
use crate::invitations::to_you::InvitationToYou;
use crate::members::listed::Role;

/// News for the account, kept by the notifications feature until it is put away.
/// Unlike an invitation, it asks for no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    pub id: String,
    pub version: u64,
    pub noted_at: OffsetDateTime,
    pub project_name: Option<String>,
    pub by_name: Option<String>,
    pub told: Told,
}

/// What a notice tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    RoleChanged {
        role: Role,
    },
    /// Someone mentioned the account in a piece of feedback, which can be opened on its own page.
    Mentioned {
        project: String,
        feedback: FeedbackId,
    },
    /// Something was shared with the account by a link made for its address, which opens the joining page.
    SharedWithYou {
        token: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Invitation(InvitationToYou),
    News(News),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Invitations,
    Shared,
    Mentions,
    Roles,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Invitations,
        Group::Shared,
        Group::Mentions,
        Group::Roles,
    ];

    pub fn message(self) -> &'static str {
        match self {
            Self::Invitations => "notifications-invitations",
            Self::Shared => "notifications-shared",
            Self::Mentions => "notifications-mentions",
            Self::Roles => "notifications-roles",
        }
    }
}

impl Notice {
    pub fn group(&self) -> Group {
        match self {
            Self::Invitation(_) => Group::Invitations,
            Self::News(News {
                told: Told::RoleChanged { .. },
                ..
            }) => Group::Roles,
            Self::News(News {
                told: Told::Mentioned { .. },
                ..
            }) => Group::Mentions,
            Self::News(News {
                told: Told::SharedWithYou { .. },
                ..
            }) => Group::Shared,
        }
    }
}
