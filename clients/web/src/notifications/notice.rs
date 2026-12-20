use time::OffsetDateTime;

use crate::feedback::model::FeedbackId;
use crate::guests::model::Subject;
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
    pub by: Option<String>,
    pub by_name: Option<String>,
    /// Whether whoever it is from gave feedback as a guest to its project, so they are named as one.
    pub by_a_guest: bool,
    pub told: Told,
}

/// What a notice tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    RoleChanged {
        role: Role,
    },
    /// Someone mentioned the account in a piece of feedback, which can be opened on its own page;
    /// for an account outside the project, in the subject shared with it that it reads the piece in.
    Mentioned {
        project: String,
        feedback: FeedbackId,
        subject: Option<Subject>,
    },
    /// Someone left feedback on a reading copy the account watches, in one submission,
    /// leading to the copy.
    FeedbackGiven {
        project: String,
        copy: String,
        comments: u32,
        remarks: u32,
        by_a_guest: Option<GuestGiver>,
    },
    /// Someone replied in a thread the account watches, leading to the comment the thread is on;
    /// for an account outside the project, in the subject shared with it that it reads the thread in.
    Replied {
        project: String,
        feedback: FeedbackId,
        subject: Option<Subject>,
        by_a_guest: Option<GuestGiver>,
    },
    /// Something of a project was shared with the account by a link made for its address,
    /// which opens the joining page.
    SharedWithYou {
        project: String,
        token: String,
    },
    /// A notice for someone else, about what the account did, could not be delivered to them,
    /// so the account reaches them another way: `to` is the address typed, or the name of the account picked.
    NotDelivered {
        to: String,
        undelivered: Undelivered,
    },
}

/// Whoever gave feedback as a guest to its project: a guest without an account by the name they went by,
/// where it is known, and an account outside the project by none, as the notice's names name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestGiver {
    pub name: Option<String>,
}

impl Told {
    /// Whoever gave the feedback it tells of, where they are a guest to its project.
    pub fn by_a_guest(&self) -> Option<&GuestGiver> {
        match self {
            Self::FeedbackGiven { by_a_guest, .. } | Self::Replied { by_a_guest, .. } => {
                by_a_guest.as_ref()
            }
            Self::RoleChanged { .. }
            | Self::Mentioned { .. }
            | Self::SharedWithYou { .. }
            | Self::NotDelivered { .. } => None,
        }
    }
}

/// What a notice that could not be delivered was about, as far as the account that did it can act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undelivered {
    /// A link to a reading copy, made for an address, leading to the copy, where its links are.
    SharedWithYou { project: String, copy: String },
    /// An invitation, leading to the list of invitations it is among, where it can be withdrawn.
    Invited(InvitedInto),
}

/// What an invitation is into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedInto {
    Instance,
    Project { project: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Invitation(InvitationToYou),
    News(News),
}

/// What kind of notice it is, in the order the bell shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    NotDelivered,
    Invitations,
    Shared,
    Mentions,
    Feedback,
    Replies,
    Roles,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::NotDelivered,
        Group::Invitations,
        Group::Shared,
        Group::Mentions,
        Group::Feedback,
        Group::Replies,
        Group::Roles,
    ];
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
            Self::News(News {
                told: Told::FeedbackGiven { .. },
                ..
            }) => Group::Feedback,
            Self::News(News {
                told: Told::Replied { .. },
                ..
            }) => Group::Replies,
            Self::News(News {
                told: Told::NotDelivered { .. },
                ..
            }) => Group::NotDelivered,
        }
    }
}
