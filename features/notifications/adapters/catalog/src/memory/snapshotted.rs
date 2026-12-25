use std::collections::HashMap;

use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use notifications_core::{
    About, Channel, FeedbackLink, GuestGiver, GuestInvitationLink, GuestLink, InvitationLink,
    InvitedInto, NoticeId, NoticeSummary, ProjectLink, Quote, Quoted, ReadingCopyLink, Role,
    Sharable, Shared, SubmissionLink, Undelivered,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::InMemoryNoticeCatalog;

#[derive(Serialize, Deserialize)]
struct Written {
    notices: Vec<WrittenNotice>,
    claims: Vec<WrittenClaim>,
}

#[derive(Serialize, Deserialize)]
struct WrittenNotice {
    id: String,
    version: u64,
    account: Option<String>,
    about: WrittenAbout,
    channels: Vec<WrittenChannel>,
    #[serde(with = "time::serde::rfc3339")]
    noted_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    dismissed_at: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
struct WrittenClaim {
    notice: String,
    channel: WrittenChannel,
    #[serde(with = "time::serde::rfc3339")]
    claimed_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenChannel {
    Bell,
    Mail,
}

#[derive(Serialize, Deserialize)]
enum WrittenAbout {
    RoleChanged {
        project: String,
        role: WrittenRole,
        by: Option<String>,
    },
    Mentioned {
        project: String,
        feedback: String,
        by: String,
        as_guest_in: Option<WrittenSharable>,
        quote: Option<WrittenQuote>,
    },
    GuestMentioned {
        guest: String,
        project: String,
        feedback: String,
        subject_name: String,
        token: String,
        by: Option<String>,
        quote: Option<WrittenQuote>,
    },
    SharedWithYou {
        project: String,
        what: WrittenSharable,
        name: String,
        #[serde(with = "time::serde::rfc3339::option")]
        open_until: Option<OffsetDateTime>,
        invitation: String,
        token: String,
        forget_token: Option<String>,
        asks_password: bool,
        by: Option<String>,
        for_account: bool,
    },
    NotDelivered {
        to: WrittenUndelivered,
        about: Box<WrittenAbout>,
    },
    FeedbackGiven {
        project: String,
        on: WrittenSharable,
        submission: String,
        comments: u32,
        remarks: u32,
        by: Option<String>,
        by_a_guest: Option<WrittenGuestGiver>,
    },
    Replied {
        project: String,
        thread: String,
        submission: String,
        by: Option<String>,
        by_a_guest: Option<WrittenGuestGiver>,
        as_guest_in: Option<WrittenSharable>,
    },
    Invited {
        into: WrittenInvitedInto,
        invitation: String,
        token: String,
        by: Option<String>,
        for_account: bool,
    },
}

#[derive(Serialize, Deserialize)]
enum WrittenRole {
    Owner,
    Author,
    Reader,
}

#[derive(Serialize, Deserialize)]
enum WrittenSharable {
    ReadingCopy(String),
}

#[derive(Serialize, Deserialize)]
struct WrittenQuote {
    passage: Option<String>,
    said: Vec<WrittenQuoted>,
}

#[derive(Serialize, Deserialize)]
enum WrittenQuoted {
    Text(String),
    Account(String),
    Guest(Option<String>),
}

#[derive(Serialize, Deserialize)]
enum WrittenUndelivered {
    Address(String),
    Account(String),
}

#[derive(Serialize, Deserialize)]
struct WrittenGuestGiver {
    name: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum WrittenInvitedInto {
    Instance,
    Project { project: String, role: WrittenRole },
}

/// Every notice listed, with whom it is for, what it is about, its channels and moments,
/// and every delivery claimed, with when it was claimed.
impl Snapshotted for InMemoryNoticeCatalog {
    fn held(&self) -> Value {
        let mut notices: Vec<WrittenNotice> =
            self.read().values().map(WrittenNotice::from).collect();
        notices.sort_by(|one, other| one.id.cmp(&other.id));
        let mut claims: Vec<WrittenClaim> = self
            .claims
            .read()
            .expect("notice catalog lock poisoned")
            .iter()
            .map(|((notice, channel), claimed_at)| WrittenClaim {
                notice: notice.to_string(),
                channel: WrittenChannel::from(*channel),
                claimed_at: *claimed_at,
            })
            .collect();
        claims.sort_by(|one, other| {
            (&one.notice, Channel::from(&one.channel))
                .cmp(&(&other.notice, Channel::from(&other.channel)))
        });

        snapshots::written(&Written { notices, claims })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut notices = HashMap::new();
        for each in written.notices {
            let summary = NoticeSummary::try_from(each)?;
            notices.insert(summary.id, summary);
        }
        let mut claims = HashMap::new();
        for each in written.claims {
            claims.insert(
                (
                    crate::memory::snapshotted::notice(&each.notice)?,
                    Channel::from(&each.channel),
                ),
                each.claimed_at,
            );
        }
        *self.write() = notices;
        *self.claims.write().expect("notice catalog lock poisoned") = claims;

        Ok(())
    }
}

fn notice(written: &str) -> Result<NoticeId, Unreadable> {
    written.parse().map_err(|invalid| Unreadable {
        why: format!("{written:?} is no notice: {invalid}"),
    })
}

impl From<&NoticeSummary> for WrittenNotice {
    fn from(summary: &NoticeSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            version: summary.version.count(),
            account: summary.account.as_ref().map(AccountId::to_string),
            about: WrittenAbout::from(&summary.about),
            channels: summary
                .channels
                .iter()
                .copied()
                .map(WrittenChannel::from)
                .collect(),
            noted_at: summary.noted_at,
            dismissed_at: summary.dismissed_at,
        }
    }
}

impl TryFrom<WrittenNotice> for NoticeSummary {
    type Error = Unreadable;

    fn try_from(written: WrittenNotice) -> Result<Self, Unreadable> {
        Ok(Self {
            id: crate::memory::snapshotted::notice(&written.id)?,
            version: Version::of(written.version),
            account: written.account.map(AccountId::from),
            about: About::try_from(written.about)?,
            channels: written.channels.iter().map(Channel::from).collect(),
            noted_at: written.noted_at,
            dismissed_at: written.dismissed_at,
        })
    }
}

impl From<&About> for WrittenAbout {
    fn from(about: &About) -> Self {
        match about {
            About::RoleChanged { project, role, by } => Self::RoleChanged {
                project: project.to_string(),
                role: WrittenRole::from(*role),
                by: by.as_ref().map(AccountId::to_string),
            },
            About::Mentioned {
                project,
                feedback,
                by,
                as_guest_in,
                quote,
            } => Self::Mentioned {
                project: project.to_string(),
                feedback: feedback.to_string(),
                by: by.to_string(),
                as_guest_in: as_guest_in.as_ref().map(WrittenSharable::from),
                quote: quote.as_ref().map(WrittenQuote::from),
            },
            About::GuestMentioned {
                guest,
                project,
                feedback,
                subject_name,
                token,
                by,
                quote,
            } => Self::GuestMentioned {
                guest: guest.to_string(),
                project: project.to_string(),
                feedback: feedback.to_string(),
                subject_name: subject_name.clone(),
                token: token.clone(),
                by: by.as_ref().map(AccountId::to_string),
                quote: quote.as_ref().map(WrittenQuote::from),
            },
            About::SharedWithYou {
                project,
                shared,
                invitation,
                token,
                forget_token,
                asks_password,
                by,
                for_account,
            } => Self::SharedWithYou {
                project: project.to_string(),
                what: WrittenSharable::from(&shared.what),
                name: shared.name.clone(),
                open_until: shared.open_until,
                invitation: invitation.to_string(),
                token: token.clone(),
                forget_token: forget_token.clone(),
                asks_password: *asks_password,
                by: by.as_ref().map(AccountId::to_string),
                for_account: *for_account,
            },
            About::NotDelivered { to, about } => Self::NotDelivered {
                to: match to {
                    Undelivered::Address(address) => {
                        WrittenUndelivered::Address(address.as_str().to_owned())
                    }
                    Undelivered::Account(account) => {
                        WrittenUndelivered::Account(account.to_string())
                    }
                },
                about: Box::new(Self::from(about.as_ref())),
            },
            About::FeedbackGiven {
                project,
                on,
                submission,
                comments,
                remarks,
                by,
                by_a_guest,
            } => Self::FeedbackGiven {
                project: project.to_string(),
                on: WrittenSharable::from(on),
                submission: submission.to_string(),
                comments: *comments,
                remarks: *remarks,
                by: by.as_ref().map(AccountId::to_string),
                by_a_guest: by_a_guest.as_ref().map(WrittenGuestGiver::from),
            },
            About::Replied {
                project,
                thread,
                submission,
                by,
                by_a_guest,
                as_guest_in,
            } => Self::Replied {
                project: project.to_string(),
                thread: thread.to_string(),
                submission: submission.to_string(),
                by: by.as_ref().map(AccountId::to_string),
                by_a_guest: by_a_guest.as_ref().map(WrittenGuestGiver::from),
                as_guest_in: as_guest_in.as_ref().map(WrittenSharable::from),
            },
            About::Invited {
                into,
                invitation,
                token,
                by,
                for_account,
            } => Self::Invited {
                into: match into {
                    InvitedInto::Instance => WrittenInvitedInto::Instance,
                    InvitedInto::Project { project, role } => WrittenInvitedInto::Project {
                        project: project.to_string(),
                        role: WrittenRole::from(*role),
                    },
                },
                invitation: invitation.to_string(),
                token: token.clone(),
                by: by.as_ref().map(AccountId::to_string),
                for_account: *for_account,
            },
        }
    }
}

impl TryFrom<WrittenAbout> for About {
    type Error = Unreadable;

    fn try_from(written: WrittenAbout) -> Result<Self, Unreadable> {
        Ok(match written {
            WrittenAbout::RoleChanged { project, role, by } => Self::RoleChanged {
                project: ProjectLink::from(project.as_str()),
                role: Role::from(role),
                by: by.map(AccountId::from),
            },
            WrittenAbout::Mentioned {
                project,
                feedback,
                by,
                as_guest_in,
                quote,
            } => Self::Mentioned {
                project: ProjectLink::from(project.as_str()),
                feedback: FeedbackLink::from(feedback.as_str()),
                by: AccountId::from(by),
                as_guest_in: as_guest_in.map(Sharable::from),
                quote: quote.map(Quote::from),
            },
            WrittenAbout::GuestMentioned {
                guest,
                project,
                feedback,
                subject_name,
                token,
                by,
                quote,
            } => Self::GuestMentioned {
                guest: GuestLink::from(guest.as_str()),
                project: ProjectLink::from(project.as_str()),
                feedback: FeedbackLink::from(feedback.as_str()),
                subject_name,
                token,
                by: by.map(AccountId::from),
                quote: quote.map(Quote::from),
            },
            WrittenAbout::SharedWithYou {
                project,
                what,
                name,
                open_until,
                invitation,
                token,
                forget_token,
                asks_password,
                by,
                for_account,
            } => Self::SharedWithYou {
                project: ProjectLink::from(project.as_str()),
                shared: Shared {
                    what: Sharable::from(what),
                    name,
                    open_until,
                },
                invitation: GuestInvitationLink::from(invitation.as_str()),
                token,
                forget_token,
                asks_password,
                by: by.map(AccountId::from),
                for_account,
            },
            WrittenAbout::NotDelivered { to, about } => {
                Self::NotDelivered {
                    to: match to {
                        WrittenUndelivered::Address(address) => Undelivered::Address(
                            EmailAddress::new(&address).map_err(|invalid| Unreadable {
                                why: format!("{address:?} is no address: {invalid}"),
                            })?,
                        ),
                        WrittenUndelivered::Account(account) => {
                            Undelivered::Account(AccountId::from(account))
                        }
                    },
                    about: Box::new(Self::try_from(*about)?),
                }
            }
            WrittenAbout::FeedbackGiven {
                project,
                on,
                submission,
                comments,
                remarks,
                by,
                by_a_guest,
            } => Self::FeedbackGiven {
                project: ProjectLink::from(project.as_str()),
                on: Sharable::from(on),
                submission: SubmissionLink::from(submission.as_str()),
                comments,
                remarks,
                by: by.map(AccountId::from),
                by_a_guest: by_a_guest.map(GuestGiver::from),
            },
            WrittenAbout::Replied {
                project,
                thread,
                submission,
                by,
                by_a_guest,
                as_guest_in,
            } => Self::Replied {
                project: ProjectLink::from(project.as_str()),
                thread: FeedbackLink::from(thread.as_str()),
                submission: SubmissionLink::from(submission.as_str()),
                by: by.map(AccountId::from),
                by_a_guest: by_a_guest.map(GuestGiver::from),
                as_guest_in: as_guest_in.map(Sharable::from),
            },
            WrittenAbout::Invited {
                into,
                invitation,
                token,
                by,
                for_account,
            } => Self::Invited {
                into: match into {
                    WrittenInvitedInto::Instance => InvitedInto::Instance,
                    WrittenInvitedInto::Project { project, role } => InvitedInto::Project {
                        project: ProjectLink::from(project.as_str()),
                        role: Role::from(role),
                    },
                },
                invitation: InvitationLink::from(invitation.as_str()),
                token,
                by: by.map(AccountId::from),
                for_account,
            },
        })
    }
}

impl From<Channel> for WrittenChannel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::Bell => Self::Bell,
            Channel::Mail => Self::Mail,
        }
    }
}

impl From<&WrittenChannel> for Channel {
    fn from(written: &WrittenChannel) -> Self {
        match written {
            WrittenChannel::Bell => Self::Bell,
            WrittenChannel::Mail => Self::Mail,
        }
    }
}

impl From<Role> for WrittenRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Author => Self::Author,
            Role::Reader => Self::Reader,
        }
    }
}

impl From<WrittenRole> for Role {
    fn from(written: WrittenRole) -> Self {
        match written {
            WrittenRole::Owner => Self::Owner,
            WrittenRole::Author => Self::Author,
            WrittenRole::Reader => Self::Reader,
        }
    }
}

impl From<&Sharable> for WrittenSharable {
    fn from(sharable: &Sharable) -> Self {
        match sharable {
            Sharable::ReadingCopy(copy) => Self::ReadingCopy(copy.to_string()),
        }
    }
}

impl From<WrittenSharable> for Sharable {
    fn from(written: WrittenSharable) -> Self {
        match written {
            WrittenSharable::ReadingCopy(copy) => {
                Self::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
            }
        }
    }
}

impl From<&Quote> for WrittenQuote {
    fn from(quote: &Quote) -> Self {
        Self {
            passage: quote.passage.clone(),
            said: quote
                .said
                .iter()
                .map(|stretch| match stretch {
                    Quoted::Text(text) => WrittenQuoted::Text(text.clone()),
                    Quoted::Account(account) => WrittenQuoted::Account(account.to_string()),
                    Quoted::Guest(name) => WrittenQuoted::Guest(name.clone()),
                })
                .collect(),
        }
    }
}

impl From<WrittenQuote> for Quote {
    fn from(written: WrittenQuote) -> Self {
        Self {
            passage: written.passage,
            said: written
                .said
                .into_iter()
                .map(|stretch| match stretch {
                    WrittenQuoted::Text(text) => Quoted::Text(text),
                    WrittenQuoted::Account(account) => Quoted::Account(AccountId::from(account)),
                    WrittenQuoted::Guest(name) => Quoted::Guest(name),
                })
                .collect(),
        }
    }
}

impl From<&GuestGiver> for WrittenGuestGiver {
    fn from(guest: &GuestGiver) -> Self {
        Self {
            name: guest.name.clone(),
        }
    }
}

impl From<WrittenGuestGiver> for GuestGiver {
    fn from(written: WrittenGuestGiver) -> Self {
        Self { name: written.name }
    }
}
