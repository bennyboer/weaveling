use clock::text;
use notifications_contract::{
    AboutDTO, ChannelDTO, InvitedIntoDTO, NoticeDTO, NotificationSettingDTO,
    NotificationSettingsDTO, SharedDTO, kind, role,
};
use notifications_core::{
    About, Channel, Channels, InvitedInto, Names, NoticeKind, NoticeSummary, NotificationSettings,
    Role, Sharable, Undelivered,
};
use std::collections::BTreeMap;

pub(crate) fn to_dto(summary: &NoticeSummary, names: &Names) -> NoticeDTO {
    NoticeDTO {
        names: named_in(&summary.about, names),
        id: summary.id.to_string(),
        version: summary.version.count(),
        noted_at: text::serialize(summary.noted_at),
        about: crate::transformer::about_dto(&summary.about),
    }
}

fn about_dto(about: &About) -> AboutDTO {
    match about {
        About::RoleChanged { project, role, by } => AboutDTO::RoleChanged {
            project: project.to_string(),
            role: named(*role).to_owned(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::Replied {
            project,
            thread,
            submission,
            by,
        } => AboutDTO::Replied {
            project: project.to_string(),
            feedback: thread.to_string(),
            submission: submission.to_string(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::FeedbackGiven {
            project,
            on: Sharable::ReadingCopy(copy),
            submission,
            comments,
            remarks,
            by,
        } => AboutDTO::FeedbackGiven {
            project: project.to_string(),
            subject: SharedDTO::ReadingCopy(copy.to_string()),
            submission: submission.to_string(),
            comments: *comments,
            remarks: *remarks,
            by: by.as_ref().map(ToString::to_string),
        },
        About::Mentioned {
            project,
            feedback,
            by,
            as_guest_in,
            ..
        } => AboutDTO::Mentioned {
            project: project.to_string(),
            feedback: feedback.to_string(),
            by: by.to_string(),
            subject: as_guest_in.as_ref().map(|shared| match shared {
                Sharable::ReadingCopy(copy) => SharedDTO::ReadingCopy(copy.to_string()),
            }),
        },
        About::GuestMentioned {
            project,
            feedback,
            subject_name,
            by,
            ..
        } => AboutDTO::GuestMentioned {
            project: project.to_string(),
            feedback: feedback.to_string(),
            subject_name: subject_name.clone(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::SharedWithYou {
            project,
            shared,
            invitation,
            token,
            by,
            ..
        } => AboutDTO::SharedWithYou {
            project: project.to_string(),
            shared: match &shared.what {
                Sharable::ReadingCopy(copy) => SharedDTO::ReadingCopy(copy.to_string()),
            },
            invitation: invitation.to_string(),
            token: token.clone(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::NotDelivered { to, about } => AboutDTO::NotDelivered {
            to: match to {
                Undelivered::Address(email) => Some(email.to_string()),
                Undelivered::Account(_) => None,
            },
            to_account: match to {
                Undelivered::Account(account) => Some(account.to_string()),
                Undelivered::Address(_) => None,
            },
            about: Box::new(crate::transformer::about_dto(about)),
        },
        About::Invited {
            into,
            invitation,
            by,
            ..
        } => AboutDTO::Invited {
            into: match into {
                InvitedInto::Instance => InvitedIntoDTO::Instance,
                InvitedInto::Project { project, role } => InvitedIntoDTO::Project {
                    project: project.to_string(),
                    role: named(*role).to_owned(),
                },
            },
            invitation: invitation.to_string(),
            by: by.as_ref().map(ToString::to_string),
        },
    }
}

fn named_in(about: &About, names: &Names) -> BTreeMap<String, String> {
    let project = about.project().and_then(|project| {
        names
            .projects
            .get(project)
            .map(|name| (project.to_string(), name.clone()))
    });
    let people = about.accounts().into_iter().filter_map(|account| {
        names
            .people
            .get(account)
            .map(|name| (account.to_string(), name.clone()))
    });

    project.into_iter().chain(people).collect()
}

fn named(given: Role) -> &'static str {
    match given {
        Role::Owner => role::OWNER,
        Role::Author => role::AUTHOR,
        Role::Reader => role::READER,
    }
}

/// The channels each kind of notice reaches the account by, every kind told.
pub(crate) fn settings_dto(settings: &NotificationSettings) -> NotificationSettingsDTO {
    NotificationSettingsDTO {
        settings: NoticeKind::ALL
            .into_iter()
            .map(|kind| NotificationSettingDTO {
                kind: kind_name(kind).to_owned(),
                channels: settings
                    .channels_for(kind)
                    .into_iter()
                    .map(channel_dto)
                    .collect(),
            })
            .collect(),
    }
}

/// The kind of notice the path names, if there is one.
pub(crate) fn kind_named(named: &str) -> Option<NoticeKind> {
    NoticeKind::ALL
        .into_iter()
        .find(|kind| kind_name(*kind) == named)
}

/// The channels chosen, each counting once.
pub(crate) fn channels_of(chosen: &[ChannelDTO]) -> Channels {
    chosen.iter().copied().map(channel_of).collect()
}

pub(crate) fn channel_of(told: ChannelDTO) -> Channel {
    match told {
        ChannelDTO::Bell => Channel::Bell,
        ChannelDTO::Mail => Channel::Mail,
    }
}

fn kind_name(of: NoticeKind) -> &'static str {
    match of {
        NoticeKind::Mentioned => kind::MENTIONED,
        NoticeKind::FeedbackGiven => kind::FEEDBACK_GIVEN,
        NoticeKind::Replied => kind::REPLIED,
        NoticeKind::SharedWithYou => kind::SHARED_WITH_YOU,
        NoticeKind::InvitedToProject => kind::INVITED_TO_PROJECT,
        NoticeKind::RoleChanged => kind::ROLE_CHANGED,
    }
}

fn channel_dto(channel: Channel) -> ChannelDTO {
    match channel {
        Channel::Bell => ChannelDTO::Bell,
        Channel::Mail => ChannelDTO::Mail,
    }
}
