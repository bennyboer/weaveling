mod settings;

use email::{EmailAddress, InvalidEmailAddress};
use eventsourcing::{AccountId, Codec};
use notifications_core::{
    About, Channel, FeedbackLink, GuestGiver, GuestInvitationLink, GuestLink, InvitationLink,
    InvitedInto, NoticeEvent, ProjectLink, Quote, Quoted, ReadingCopyLink, Recipient, Role,
    Sharable, Shared, SubmissionLink, Undelivered,
};
use serde::{Deserialize, Serialize};
use speech::Language;
use time::OffsetDateTime;

use crate::settings::StoredChannel;

pub use settings::settings_codec;

#[derive(Serialize, Deserialize)]
enum StoredRecipient {
    Account(String),
    Address { email: String, language: String },
}

#[derive(Serialize, Deserialize)]
enum StoredNoticeEvent {
    Noted {
        recipient: StoredRecipient,
        about: StoredAbout,
        #[serde(default = "settings::by_bell")]
        channels: Vec<StoredChannel>,
    },
    Dismissed,
    DeliveryClaimed {
        channel: StoredChannel,
    },
    Delivered {
        channel: StoredChannel,
    },
    NotDelivered {
        channel: StoredChannel,
    },
    Snapshotted {
        recipient: StoredRecipient,
        about: StoredAbout,
        #[serde(default = "settings::by_bell")]
        channels: Vec<StoredChannel>,
        #[serde(with = "time::serde::rfc3339")]
        noted_at: OffsetDateTime,
        #[serde(default, with = "time::serde::rfc3339::option")]
        dismissed_at: Option<OffsetDateTime>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        claimed: Vec<StoredChannel>,
        #[serde(default)]
        deliveries: Vec<StoredDelivery>,
    },
}

/// Whether a notice went out by one of its channels.
#[derive(Serialize, Deserialize)]
struct StoredDelivery {
    channel: StoredChannel,
    delivered: bool,
}

/// Whoever gave feedback as a guest to its project, as a notice keeps them.
#[derive(Serialize, Deserialize)]
struct StoredGuestGiver {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl From<&GuestGiver> for StoredGuestGiver {
    fn from(guest: &GuestGiver) -> Self {
        Self {
            name: guest.name.clone(),
        }
    }
}

impl From<StoredGuestGiver> for GuestGiver {
    fn from(stored: StoredGuestGiver) -> Self {
        Self { name: stored.name }
    }
}

#[derive(Serialize, Deserialize)]
enum StoredAbout {
    RoleChanged {
        project: String,
        role: StoredRole,
        by: Option<String>,
    },
    Replied {
        project: String,
        thread: String,
        submission: String,
        by: Option<String>,
        #[serde(default)]
        by_a_guest: Option<StoredGuestGiver>,
        #[serde(default)]
        as_guest_in: Option<StoredSharable>,
    },
    FeedbackGiven {
        project: String,
        on: StoredSharable,
        submission: String,
        comments: u32,
        remarks: u32,
        by: Option<String>,
        #[serde(default)]
        by_a_guest: Option<StoredGuestGiver>,
    },
    Mentioned {
        project: String,
        feedback: String,
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_guest_in: Option<StoredSharable>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quote: Option<StoredQuote>,
    },
    GuestMentioned {
        guest: String,
        project: String,
        feedback: String,
        subject_name: String,
        token: String,
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quote: Option<StoredQuote>,
    },
    SharedWithYou {
        project: String,
        shared: StoredShared,
        invitation: String,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forget_token: Option<String>,
        asks_password: bool,
        by: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_account: bool,
    },
    NotDelivered {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_account: Option<String>,
        about: Box<StoredAbout>,
    },
    Invited {
        into: StoredInvitedInto,
        invitation: String,
        token: String,
        by: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_account: bool,
    },
}

#[derive(Serialize, Deserialize)]
enum StoredInvitedInto {
    Instance,
    Project { project: String, role: StoredRole },
}

#[derive(Serialize, Deserialize)]
struct StoredShared {
    what: StoredSharable,
    name: String,
    #[serde(with = "time::serde::rfc3339::option")]
    open_until: Option<OffsetDateTime>,
}

#[derive(Serialize, Deserialize)]
enum StoredSharable {
    ReadingCopy(String),
}

#[derive(Serialize, Deserialize)]
enum StoredRole {
    Owner,
    Author,
    Reader,
}

pub fn codec() -> Codec<NoticeEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredNoticeEvent::from(event))
                .expect("a stored notice event is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredNoticeEvent>(body)
                .ok()
                .and_then(|stored| NoticeEvent::try_from(stored).ok())
        },
    }
}

impl From<&NoticeEvent> for StoredNoticeEvent {
    fn from(event: &NoticeEvent) -> Self {
        match event {
            NoticeEvent::Noted {
                recipient,
                about,
                channels,
            } => Self::Noted {
                recipient: StoredRecipient::from(recipient),
                about: StoredAbout::from(about),
                channels: settings::stored(channels),
            },
            NoticeEvent::Dismissed => Self::Dismissed,
            NoticeEvent::DeliveryClaimed { channel } => Self::DeliveryClaimed {
                channel: StoredChannel::from(*channel),
            },
            NoticeEvent::Delivered { channel } => Self::Delivered {
                channel: StoredChannel::from(*channel),
            },
            NoticeEvent::NotDelivered { channel } => Self::NotDelivered {
                channel: StoredChannel::from(*channel),
            },
            NoticeEvent::Snapshotted {
                recipient,
                about,
                channels,
                noted_at,
                dismissed_at,
                claimed,
                deliveries,
            } => Self::Snapshotted {
                recipient: StoredRecipient::from(recipient),
                about: StoredAbout::from(about),
                channels: settings::stored(channels),
                noted_at: *noted_at,
                dismissed_at: *dismissed_at,
                claimed: claimed.iter().copied().map(StoredChannel::from).collect(),
                deliveries: deliveries
                    .iter()
                    .map(|(channel, delivered)| StoredDelivery {
                        channel: StoredChannel::from(*channel),
                        delivered: *delivered,
                    })
                    .collect(),
            },
        }
    }
}

impl From<&Recipient> for StoredRecipient {
    fn from(recipient: &Recipient) -> Self {
        match recipient {
            Recipient::Account(account) => Self::Account(account.to_string()),
            Recipient::Address { email, language } => Self::Address {
                email: email.as_str().to_owned(),
                language: language.tag().to_owned(),
            },
        }
    }
}

impl TryFrom<StoredRecipient> for Recipient {
    type Error = InvalidEmailAddress;

    fn try_from(stored: StoredRecipient) -> Result<Self, InvalidEmailAddress> {
        Ok(match stored {
            StoredRecipient::Account(account) => Self::Account(AccountId::from(account)),
            StoredRecipient::Address { email, language } => Self::Address {
                email: EmailAddress::new(&email)?,
                language: Language::told(&language).unwrap_or_default(),
            },
        })
    }
}

/// A notice's event read back; one for an address that is none, is none.
impl TryFrom<StoredNoticeEvent> for NoticeEvent {
    type Error = InvalidEmailAddress;

    fn try_from(stored: StoredNoticeEvent) -> Result<Self, InvalidEmailAddress> {
        Ok(match stored {
            StoredNoticeEvent::Noted {
                recipient,
                about,
                channels,
            } => Self::Noted {
                recipient: Recipient::try_from(recipient)?,
                about: About::try_from(about)?,
                channels: settings::read(channels),
            },
            StoredNoticeEvent::Dismissed => Self::Dismissed,
            StoredNoticeEvent::DeliveryClaimed { channel } => Self::DeliveryClaimed {
                channel: Channel::from(channel),
            },
            StoredNoticeEvent::Delivered { channel } => Self::Delivered {
                channel: Channel::from(channel),
            },
            StoredNoticeEvent::NotDelivered { channel } => Self::NotDelivered {
                channel: Channel::from(channel),
            },
            StoredNoticeEvent::Snapshotted {
                recipient,
                about,
                channels,
                noted_at,
                dismissed_at,
                claimed,
                deliveries,
            } => Self::Snapshotted {
                recipient: Recipient::try_from(recipient)?,
                about: About::try_from(about)?,
                channels: settings::read(channels),
                noted_at,
                dismissed_at,
                claimed: claimed.into_iter().map(Channel::from).collect(),
                deliveries: deliveries
                    .into_iter()
                    .map(|kept| (Channel::from(kept.channel), kept.delivered))
                    .collect(),
            },
        })
    }
}

#[derive(Serialize, Deserialize)]
struct StoredQuote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passage: Option<String>,
    said: Vec<StoredQuoted>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum StoredQuoted {
    Text(String),
    Account(String),
    Guest(Option<String>),
}

impl From<&Quote> for StoredQuote {
    fn from(quote: &Quote) -> Self {
        Self {
            passage: quote.passage.clone(),
            said: quote
                .said
                .iter()
                .map(|stretch| match stretch {
                    Quoted::Text(text) => StoredQuoted::Text(text.clone()),
                    Quoted::Account(account) => StoredQuoted::Account(account.to_string()),
                    Quoted::Guest(name) => StoredQuoted::Guest(name.clone()),
                })
                .collect(),
        }
    }
}

impl From<StoredQuote> for Quote {
    fn from(stored: StoredQuote) -> Self {
        Self {
            passage: stored.passage,
            said: stored
                .said
                .into_iter()
                .map(|stretch| match stretch {
                    StoredQuoted::Text(text) => Quoted::Text(text),
                    StoredQuoted::Account(account) => Quoted::Account(AccountId::from(account)),
                    StoredQuoted::Guest(name) => Quoted::Guest(name),
                })
                .collect(),
        }
    }
}

impl From<&About> for StoredAbout {
    fn from(about: &About) -> Self {
        match about {
            About::RoleChanged { project, role, by } => Self::RoleChanged {
                project: project.to_string(),
                role: StoredRole::from(*role),
                by: by.as_ref().map(ToString::to_string),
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
                by: by.as_ref().map(ToString::to_string),
                by_a_guest: by_a_guest.as_ref().map(StoredGuestGiver::from),
                as_guest_in: as_guest_in.as_ref().map(|shared| match shared {
                    Sharable::ReadingCopy(copy) => StoredSharable::ReadingCopy(copy.to_string()),
                }),
            },
            About::FeedbackGiven {
                project,
                on: Sharable::ReadingCopy(copy),
                submission,
                comments,
                remarks,
                by,
                by_a_guest,
            } => Self::FeedbackGiven {
                project: project.to_string(),
                on: StoredSharable::ReadingCopy(copy.to_string()),
                submission: submission.to_string(),
                comments: *comments,
                remarks: *remarks,
                by: by.as_ref().map(ToString::to_string),
                by_a_guest: by_a_guest.as_ref().map(StoredGuestGiver::from),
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
                as_guest_in: as_guest_in.as_ref().map(|shared| match shared {
                    Sharable::ReadingCopy(copy) => StoredSharable::ReadingCopy(copy.to_string()),
                }),
                quote: quote.as_ref().map(StoredQuote::from),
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
                by: by.as_ref().map(ToString::to_string),
                quote: quote.as_ref().map(StoredQuote::from),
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
                shared: StoredShared {
                    what: match &shared.what {
                        Sharable::ReadingCopy(copy) => {
                            StoredSharable::ReadingCopy(copy.to_string())
                        }
                    },
                    name: shared.name.clone(),
                    open_until: shared.open_until,
                },
                invitation: invitation.to_string(),
                token: token.clone(),
                forget_token: forget_token.clone(),
                asks_password: *asks_password,
                by: by.as_ref().map(ToString::to_string),
                for_account: *for_account,
            },
            About::NotDelivered { to, about } => Self::NotDelivered {
                to: match to {
                    Undelivered::Address(email) => Some(email.as_str().to_owned()),
                    Undelivered::Account(_) => None,
                },
                to_account: match to {
                    Undelivered::Account(account) => Some(account.to_string()),
                    Undelivered::Address(_) => None,
                },
                about: Box::new(Self::from(&**about)),
            },
            About::Invited {
                into,
                invitation,
                token,
                by,
                for_account,
            } => Self::Invited {
                into: match into {
                    InvitedInto::Instance => StoredInvitedInto::Instance,
                    InvitedInto::Project { project, role } => StoredInvitedInto::Project {
                        project: project.to_string(),
                        role: StoredRole::from(*role),
                    },
                },
                invitation: invitation.to_string(),
                token: token.clone(),
                by: by.as_ref().map(ToString::to_string),
                for_account: *for_account,
            },
        }
    }
}

/// What a notice is about, read back; one that could not be delivered to an address that is none, is none.
impl TryFrom<StoredAbout> for About {
    type Error = InvalidEmailAddress;

    fn try_from(stored: StoredAbout) -> Result<Self, InvalidEmailAddress> {
        Ok(match stored {
            StoredAbout::RoleChanged { project, role, by } => Self::RoleChanged {
                project: ProjectLink::from(project.as_str()),
                role: Role::from(role),
                by: by.map(AccountId::from),
            },
            StoredAbout::Replied {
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
                as_guest_in: as_guest_in.map(|shared| match shared {
                    StoredSharable::ReadingCopy(copy) => {
                        Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                    }
                }),
            },
            StoredAbout::FeedbackGiven {
                project,
                on: StoredSharable::ReadingCopy(copy),
                submission,
                comments,
                remarks,
                by,
                by_a_guest,
            } => Self::FeedbackGiven {
                project: ProjectLink::from(project.as_str()),
                on: Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
                submission: SubmissionLink::from(submission.as_str()),
                comments,
                remarks,
                by: by.map(AccountId::from),
                by_a_guest: by_a_guest.map(GuestGiver::from),
            },
            StoredAbout::Mentioned {
                project,
                feedback,
                by,
                as_guest_in,
                quote,
            } => Self::Mentioned {
                project: ProjectLink::from(project.as_str()),
                feedback: FeedbackLink::from(feedback.as_str()),
                by: AccountId::from(by),
                as_guest_in: as_guest_in.map(|shared| match shared {
                    StoredSharable::ReadingCopy(copy) => {
                        Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                    }
                }),
                quote: quote.map(Quote::from),
            },
            StoredAbout::GuestMentioned {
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
            StoredAbout::SharedWithYou {
                project,
                shared,
                invitation,
                token,
                forget_token,
                asks_password,
                by,
                for_account,
            } => Self::SharedWithYou {
                project: ProjectLink::from(project.as_str()),
                shared: Shared {
                    what: match shared.what {
                        StoredSharable::ReadingCopy(copy) => {
                            Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                        }
                    },
                    name: shared.name,
                    open_until: shared.open_until,
                },
                invitation: GuestInvitationLink::from(invitation.as_str()),
                token,
                forget_token,
                asks_password,
                by: by.map(AccountId::from),
                for_account,
            },
            StoredAbout::NotDelivered {
                to,
                to_account,
                about,
            } => Self::NotDelivered {
                to: match (to, to_account) {
                    (Some(email), None) => Undelivered::Address(EmailAddress::new(&email)?),
                    (None, Some(account)) => {
                        Undelivered::Account(AccountId::from(account.as_str()))
                    }
                    _ => return Err(InvalidEmailAddress::Malformed),
                },
                about: Box::new(Self::try_from(*about)?),
            },
            StoredAbout::Invited {
                into,
                invitation,
                token,
                by,
                for_account,
            } => Self::Invited {
                into: match into {
                    StoredInvitedInto::Instance => InvitedInto::Instance,
                    StoredInvitedInto::Project { project, role } => InvitedInto::Project {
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

impl From<Role> for StoredRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Author => Self::Author,
            Role::Reader => Self::Reader,
        }
    }
}

impl From<StoredRole> for Role {
    fn from(stored: StoredRole) -> Self {
        match stored {
            StoredRole::Owner => Self::Owner,
            StoredRole::Author => Self::Author,
            StoredRole::Reader => Self::Reader,
        }
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::Channels;

    use super::*;

    fn round_trip(event: NoticeEvent) -> Option<NoticeEvent> {
        let codec = codec();

        (codec.event)((codec.body)(&event))
    }

    fn a_role_changed(role: Role, by: Option<&str>) -> About {
        About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role,
            by: by.map(AccountId::from),
        }
    }

    #[test]
    fn every_notice_event_reads_back_as_it_was_written() {
        // given: every notice event
        for event in [
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: a_role_changed(Role::Owner, Some("account_ada")),
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_ada")),
                channels: Channels::from([Channel::Bell]),
                about: About::NotDelivered {
                    to: Undelivered::Address(
                        EmailAddress::new("tomas@example.net").expect("an address is fine"),
                    ),
                    about: Box::new(a_role_changed(Role::Reader, Some("account_ada"))),
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Mail]),
                about: About::Invited {
                    into: InvitedInto::Project {
                        project: ProjectLink::from("project_1"),
                        role: Role::Author,
                    },
                    invitation: InvitationLink::from("invitation_1"),
                    token: "token_for_bo".to_owned(),
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Address {
                    email: EmailAddress::new("mia@example.org").expect("an address is fine"),
                    language: Language::German,
                },
                channels: Channels::from([Channel::Mail]),
                about: About::Invited {
                    into: InvitedInto::Instance,
                    invitation: InvitationLink::from("invitation_2"),
                    token: "token_for_mia".to_owned(),
                    by: None,
                    for_account: false,
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Address {
                    email: EmailAddress::new("tomas@example.net").expect("an address is fine"),
                    language: Language::German,
                },
                channels: Channels::from([Channel::Mail]),
                about: a_role_changed(Role::Reader, None),
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: a_role_changed(Role::Author, None),
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: About::Mentioned {
                    project: ProjectLink::from("project_1"),
                    feedback: FeedbackLink::from("feedback_1"),
                    by: AccountId::from("account_ada"),
                    as_guest_in: None,
                    quote: None,
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: About::Mentioned {
                    project: ProjectLink::from("project_1"),
                    feedback: FeedbackLink::from("feedback_1"),
                    by: AccountId::from("account_ada"),
                    as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
                    quote: None,
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Address {
                    email: EmailAddress::new("lena@example.org").expect("an address is fine"),
                    language: Language::German,
                },
                channels: Channels::from([Channel::Mail]),
                about: About::GuestMentioned {
                    guest: GuestLink::from("guest_lena"),
                    project: ProjectLink::from("project_1"),
                    feedback: FeedbackLink::from("feedback_1"),
                    subject_name: "Chapters 1–3".to_owned(),
                    token: "guest_lena.secret".to_owned(),
                    by: Some(AccountId::from("account_ada")),
                    quote: Some(Quote {
                        passage: Some("The shuttle flew.".to_owned()),
                        said: vec![
                            Quoted::Guest(Some("Lena".to_owned())),
                            Quoted::Text(" and ".to_owned()),
                            Quoted::Account(AccountId::from("account_bo")),
                            Quoted::Text(", look here.".to_owned()),
                            Quoted::Guest(None),
                        ],
                    }),
                },
            },
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: About::SharedWithYou {
                    project: ProjectLink::from("project_1"),
                    shared: Shared {
                        what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                        name: "Draft".to_owned(),
                        open_until: None,
                    },
                    invitation: GuestInvitationLink::from("guest_invitation_1"),
                    token: "token_for_bo".to_owned(),
                    forget_token: Some("forget_token".to_owned()),
                    asks_password: false,
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                },
            },
            NoticeEvent::Dismissed,
            NoticeEvent::DeliveryClaimed {
                channel: Channel::Mail,
            },
            NoticeEvent::Delivered {
                channel: Channel::Mail,
            },
            NoticeEvent::NotDelivered {
                channel: Channel::Mail,
            },
            NoticeEvent::Snapshotted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell, Channel::Mail]),
                about: a_role_changed(Role::Reader, Some("account_ada")),
                noted_at: OffsetDateTime::from_unix_timestamp(1_700_000_000)
                    .expect("a plausible moment"),
                dismissed_at: Some(
                    OffsetDateTime::from_unix_timestamp(1_700_000_600).expect("a plausible moment"),
                ),
                claimed: [Channel::Mail].into(),
                deliveries: [(Channel::Mail, false)].into(),
            },
        ] {
            // then: it reads back as it was written
            assert_eq!(round_trip(event.clone()), Some(event));
        }
    }

    #[test]
    fn a_notice_noted_before_it_carried_channels_reads_back_as_shown_in_the_bell() {
        // given: a notice noted as it was kept before channels were
        let kept = serde_json::json!({ "Noted": {
            "recipient": { "Account": "account_bo" },
            "about": { "RoleChanged": { "project": "project_1", "role": "Author", "by": null } },
        } });

        // when: it is read back
        let read = (codec().event)(kept);

        // then: it reaches its account by the bell
        assert_eq!(
            read,
            Some(NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                about: a_role_changed(Role::Author, None),
                channels: Channels::from([Channel::Bell]),
            })
        );
    }

    #[test]
    fn what_is_no_notice_event_reads_as_nothing() {
        // expect: what is no notice event reads as nothing
        assert_eq!(
            (codec().event)(serde_json::json!({ "Forgotten": {} })),
            None
        );
    }
}
