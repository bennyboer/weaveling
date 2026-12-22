use email::EmailAddress;
use eventsourcing::AccountId;
use notifications_core::{
    About, CatalogError, Channel, Channels, FeedbackLink, Gone, GuestGiver, GuestInvitationLink,
    GuestLink, InvitationLink, InvitedInto, ProjectLink, ReadingCopyLink, Role, Sharable, Shared,
    Subject, SubmissionLink, Undelivered,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// What a notice is about, as the list keeps it for the bell.
/// A mention's quote is not kept here: only its mail shows it, and the notice holds it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum KeptAbout {
    RoleChanged {
        role: KeptRole,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    Replied {
        submission: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_a_guest: Option<KeptGuestGiver>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_guest_in: Option<KeptSharable>,
    },
    FeedbackGiven {
        on: KeptSharable,
        submission: String,
        comments: u32,
        remarks: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_a_guest: Option<KeptGuestGiver>,
    },
    Mentioned {
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_guest_in: Option<KeptSharable>,
    },
    GuestMentioned {
        guest: String,
        subject_name: String,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    SharedWithYou {
        shared: KeptShared,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forget_token: Option<String>,
        asks_password: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_account: bool,
    },
    NotDelivered {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_account: Option<String>,
        about: Box<KeptAbout>,
    },
    Invited {
        into: KeptInvitedInto,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_account: bool,
    },
}

/// What an invitation is into, its project kept beside the notice.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum KeptInvitedInto {
    Instance,
    Project { role: KeptRole },
}

/// What was shared, as it was named and until when it was open then, in RFC 3339.
#[derive(Debug, Serialize, Deserialize)]
pub struct KeptShared {
    what: KeptSharable,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_until: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptSharable {
    ReadingCopy(String),
}

/// Whoever gave feedback as a guest to its project, as the list keeps them for the bell.
#[derive(Debug, Serialize, Deserialize)]
pub struct KeptGuestGiver {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl From<&GuestGiver> for KeptGuestGiver {
    fn from(guest: &GuestGiver) -> Self {
        Self {
            name: guest.name.clone(),
        }
    }
}

impl From<KeptGuestGiver> for GuestGiver {
    fn from(kept: KeptGuestGiver) -> Self {
        Self { name: kept.name }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeptRole {
    Owner,
    Author,
    Reader,
}

/// A channel as the list keeps it, in a JSON list beside the notice, so a new channel needs no new column.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptChannel {
    Bell,
    Mail,
}

/// A channel as the list names it in its JSON list.
pub fn to_channel_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Bell => "bell",
        Channel::Mail => "mail",
    }
}

/// A channel as the list names it, read back.
pub fn to_channel(named: &str) -> Result<Channel, CatalogError> {
    match named {
        "bell" => Ok(Channel::Bell),
        "mail" => Ok(Channel::Mail),
        other => Err(crate::kept::unreadable(format!("{other:?} is no channel"))),
    }
}

pub fn to_kept_channels(channels: &Channels) -> Vec<KeptChannel> {
    channels
        .iter()
        .map(|channel| match channel {
            Channel::Bell => KeptChannel::Bell,
            Channel::Mail => KeptChannel::Mail,
        })
        .collect()
}

pub fn to_channels(kept: Vec<KeptChannel>) -> Channels {
    kept.into_iter()
        .map(|channel| match channel {
            KeptChannel::Bell => Channel::Bell,
            KeptChannel::Mail => Channel::Mail,
        })
        .collect()
}

/// The moment kept as microseconds since the Unix epoch.
pub fn moment(stored: i64) -> Result<OffsetDateTime, CatalogError> {
    clock::from_microseconds(stored).ok_or_else(|| unreadable(format!("{stored} is no moment")))
}

pub fn unreadable(what: String) -> CatalogError {
    CatalogError::Backend(what.into())
}

pub fn project_of(about: &About) -> Option<&str> {
    about.project().map(ProjectLink::as_str)
}

const A_FEEDBACK: &str = "feedback";
const A_GUEST_INVITATION: &str = "guest-invitation";
const AN_INVITATION: &str = "invitation";
const A_GUEST: &str = "guest";

/// What is gone as the two columns of its tombstone: its kind, `guest` for a guest, and its id.
pub fn columns_of(gone: &Gone) -> (&'static str, &str) {
    match gone {
        Gone::Subject(subject) => subject_columns(subject),
        Gone::Guest(guest) => (A_GUEST, guest.as_str()),
    }
}

/// A subject as its two columns: its kind and its id.
pub fn subject_columns(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::Feedback(feedback) => (A_FEEDBACK, feedback.as_str()),
        Subject::GuestInvitation(invitation) => (A_GUEST_INVITATION, invitation.as_str()),
        Subject::Invitation(invitation) => (AN_INVITATION, invitation.as_str()),
    }
}

/// A notice's subject as its two columns, both none where it has none.
pub fn subject_of(about: &About) -> (Option<&'static str>, Option<String>) {
    match about.subject() {
        Some(subject) => {
            let (kind, id) = subject_columns(&subject);
            (Some(kind), Some(id.to_owned()))
        }
        None => (None, None),
    }
}

fn read_subject(kind: Option<String>, id: Option<String>) -> Result<Option<Subject>, CatalogError> {
    match (kind.as_deref(), id) {
        (None, None) => Ok(None),
        (Some(A_FEEDBACK), Some(id)) => {
            Ok(Some(Subject::Feedback(FeedbackLink::from(id.as_str()))))
        }
        (Some(A_GUEST_INVITATION), Some(id)) => Ok(Some(Subject::GuestInvitation(
            GuestInvitationLink::from(id.as_str()),
        ))),
        (Some(AN_INVITATION), Some(id)) => {
            Ok(Some(Subject::Invitation(InvitationLink::from(id.as_str()))))
        }
        (kind, id) => Err(unreadable(format!("{kind:?} {id:?} is no subject"))),
    }
}

pub fn to_kept_about(about: &About) -> KeptAbout {
    match about {
        About::RoleChanged { role, by, .. } => KeptAbout::RoleChanged {
            role: KeptRole::from(*role),
            by: by.as_ref().map(ToString::to_string),
        },
        About::Replied {
            submission,
            by,
            by_a_guest,
            as_guest_in,
            ..
        } => KeptAbout::Replied {
            submission: submission.to_string(),
            by: by.as_ref().map(ToString::to_string),
            by_a_guest: by_a_guest.as_ref().map(KeptGuestGiver::from),
            as_guest_in: as_guest_in.as_ref().map(|shared| match shared {
                Sharable::ReadingCopy(copy) => KeptSharable::ReadingCopy(copy.to_string()),
            }),
        },
        About::FeedbackGiven {
            on: Sharable::ReadingCopy(copy),
            submission,
            comments,
            remarks,
            by,
            by_a_guest,
            ..
        } => KeptAbout::FeedbackGiven {
            on: KeptSharable::ReadingCopy(copy.to_string()),
            submission: submission.to_string(),
            comments: *comments,
            remarks: *remarks,
            by: by.as_ref().map(ToString::to_string),
            by_a_guest: by_a_guest.as_ref().map(KeptGuestGiver::from),
        },
        About::Mentioned {
            by, as_guest_in, ..
        } => KeptAbout::Mentioned {
            by: by.to_string(),
            as_guest_in: as_guest_in.as_ref().map(|shared| match shared {
                Sharable::ReadingCopy(copy) => KeptSharable::ReadingCopy(copy.to_string()),
            }),
        },
        About::GuestMentioned {
            guest,
            subject_name,
            token,
            by,
            ..
        } => KeptAbout::GuestMentioned {
            guest: guest.to_string(),
            subject_name: subject_name.clone(),
            token: token.clone(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::SharedWithYou {
            shared,
            token,
            forget_token,
            asks_password,
            by,
            for_account,
            ..
        } => KeptAbout::SharedWithYou {
            shared: KeptShared {
                what: match &shared.what {
                    Sharable::ReadingCopy(copy) => KeptSharable::ReadingCopy(copy.to_string()),
                },
                name: shared.name.clone(),
                open_until: shared.open_until.map(clock::text::serialize),
            },
            token: token.clone(),
            forget_token: forget_token.clone(),
            asks_password: *asks_password,
            by: by.as_ref().map(ToString::to_string),
            for_account: *for_account,
        },
        About::NotDelivered { to, about } => KeptAbout::NotDelivered {
            to: match to {
                Undelivered::Address(email) => Some(email.as_str().to_owned()),
                Undelivered::Account(_) => None,
            },
            to_account: match to {
                Undelivered::Account(account) => Some(account.to_string()),
                Undelivered::Address(_) => None,
            },
            about: Box::new(crate::kept::to_kept_about(about)),
        },
        About::Invited {
            into,
            token,
            by,
            for_account,
            ..
        } => KeptAbout::Invited {
            into: match into {
                InvitedInto::Instance => KeptInvitedInto::Instance,
                InvitedInto::Project { role, .. } => KeptInvitedInto::Project {
                    role: KeptRole::from(*role),
                },
            },
            token: token.clone(),
            by: by.as_ref().map(ToString::to_string),
            for_account: *for_account,
        },
    }
}

pub fn read(
    project: Option<String>,
    subject: (Option<String>, Option<String>),
    kept: KeptAbout,
) -> Result<About, CatalogError> {
    let subject = read_subject(subject.0, subject.1)?;
    let project = project.map(|project| ProjectLink::from(project.as_str()));

    crate::kept::read_in(project, subject, kept)
}

/// The project a notice is in, which all but an invitation into the instance name.
fn named_project(project: Option<ProjectLink>) -> Result<ProjectLink, CatalogError> {
    project.ok_or_else(|| unreadable("a notice names no project".to_owned()))
}

/// What a notice is about, read in its project, if any, and with its subject,
/// as the list keeps them beside it.
fn read_in(
    project: Option<ProjectLink>,
    subject: Option<Subject>,
    kept: KeptAbout,
) -> Result<About, CatalogError> {
    match kept {
        KeptAbout::RoleChanged { role, by } => Ok(About::RoleChanged {
            project: crate::kept::named_project(project)?,
            role: Role::from(role),
            by: by.map(AccountId::from),
        }),
        KeptAbout::Replied {
            submission,
            by,
            by_a_guest,
            as_guest_in,
        } => Ok(About::Replied {
            project: crate::kept::named_project(project)?,
            thread: match subject {
                Some(Subject::Feedback(thread)) => thread,
                _ => return Err(unreadable("a reply names no thread".to_owned())),
            },
            submission: SubmissionLink::from(submission.as_str()),
            by: by.map(AccountId::from),
            by_a_guest: by_a_guest.map(GuestGiver::from),
            as_guest_in: as_guest_in.map(|shared| match shared {
                KeptSharable::ReadingCopy(copy) => {
                    Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                }
            }),
        }),
        KeptAbout::FeedbackGiven {
            on: KeptSharable::ReadingCopy(copy),
            submission,
            comments,
            remarks,
            by,
            by_a_guest,
        } => Ok(About::FeedbackGiven {
            project: crate::kept::named_project(project)?,
            on: Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
            submission: SubmissionLink::from(submission.as_str()),
            comments,
            remarks,
            by: by.map(AccountId::from),
            by_a_guest: by_a_guest.map(GuestGiver::from),
        }),
        KeptAbout::Mentioned { by, as_guest_in } => Ok(About::Mentioned {
            project: crate::kept::named_project(project)?,
            feedback: match subject {
                Some(Subject::Feedback(feedback)) => feedback,
                _ => return Err(unreadable("a mention names no feedback".to_owned())),
            },
            by: AccountId::from(by),
            as_guest_in: as_guest_in.map(|shared| match shared {
                KeptSharable::ReadingCopy(copy) => {
                    Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                }
            }),
            quote: None,
        }),
        KeptAbout::GuestMentioned {
            guest,
            subject_name,
            token,
            by,
        } => Ok(About::GuestMentioned {
            guest: GuestLink::from(guest.as_str()),
            project: crate::kept::named_project(project)?,
            feedback: match subject {
                Some(Subject::Feedback(feedback)) => feedback,
                _ => return Err(unreadable("a guest's mention names no feedback".to_owned())),
            },
            subject_name,
            token,
            by: by.map(AccountId::from),
            quote: None,
        }),
        KeptAbout::SharedWithYou {
            shared,
            token,
            forget_token,
            asks_password,
            by,
            for_account,
        } => Ok(About::SharedWithYou {
            project: crate::kept::named_project(project)?,
            shared: Shared {
                what: match shared.what {
                    KeptSharable::ReadingCopy(copy) => {
                        Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                    }
                },
                open_until: match shared.open_until {
                    Some(until) => Some(clock::text::read(&until).ok_or_else(|| {
                        unreadable(format!("{until:?} is no moment something was open until"))
                    })?),
                    None => None,
                },
                name: shared.name,
            },
            invitation: match subject {
                Some(Subject::GuestInvitation(invitation)) => invitation,
                _ => return Err(unreadable("a copy shared names no invitation".to_owned())),
            },
            token,
            forget_token,
            asks_password,
            by: by.map(AccountId::from),
            for_account,
        }),
        KeptAbout::NotDelivered {
            to,
            to_account,
            about,
        } => Ok(About::NotDelivered {
            to: match (to, to_account) {
                (Some(email), None) => Undelivered::Address(
                    EmailAddress::new(&email)
                        .map_err(|_| unreadable(format!("{email:?} is no address")))?,
                ),
                (None, Some(account)) => Undelivered::Account(AccountId::from(account.as_str())),
                _ => {
                    return Err(unreadable(
                        "a notice not delivered is to an address or an account".to_owned(),
                    ));
                }
            },
            about: Box::new(crate::kept::read_in(project, subject, *about)?),
        }),
        KeptAbout::Invited {
            into,
            token,
            by,
            for_account,
        } => Ok(About::Invited {
            into: match into {
                KeptInvitedInto::Instance => InvitedInto::Instance,
                KeptInvitedInto::Project { role } => InvitedInto::Project {
                    project: crate::kept::named_project(project)?,
                    role: Role::from(role),
                },
            },
            invitation: match subject {
                Some(Subject::Invitation(invitation)) => invitation,
                _ => return Err(unreadable("an invitation names none".to_owned())),
            },
            token,
            by: by.map(AccountId::from),
            for_account,
        }),
    }
}

impl From<Role> for KeptRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Author => Self::Author,
            Role::Reader => Self::Reader,
        }
    }
}

impl From<KeptRole> for Role {
    fn from(kept: KeptRole) -> Self {
        match kept {
            KeptRole::Owner => Self::Owner,
            KeptRole::Author => Self::Author,
            KeptRole::Reader => Self::Reader,
        }
    }
}
