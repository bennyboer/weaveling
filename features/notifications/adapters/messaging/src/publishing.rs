use eventsourcing::Recorded;
use messaging::Message;
use notifications_contract::{
    AboutDTO, ChannelDTO, InvitedIntoDTO, NoticeEventDTO, SharedDTO, role,
};
use notifications_core::{
    About, Channel, InvitedInto, NoticeEvent, Recipient, Role, SettingsEvent, Sharable, Undelivered,
};

pub fn message_for(happened: &Recorded<NoticeEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, body)
}

/// An account's notification settings are not published: nothing outside notifications reads them.
pub fn settings_message_for(_happened: &Recorded<SettingsEvent>) -> Option<Message> {
    None
}

fn body(event: &NoticeEvent) -> Option<NoticeEventDTO> {
    Some(match event {
        NoticeEvent::Noted {
            recipient, about, ..
        } => NoticeEventDTO::Noted {
            account: match recipient {
                Recipient::Account(account) => Some(account.to_string()),
                Recipient::Address { .. } => None,
            },
            about: about_dto(about),
        },
        NoticeEvent::Dismissed => NoticeEventDTO::Dismissed,
        NoticeEvent::Delivered { channel } => NoticeEventDTO::Delivered {
            channel: channel_dto(*channel),
        },
        NoticeEvent::NotDelivered { channel } => NoticeEventDTO::NotDelivered {
            channel: channel_dto(*channel),
        },
        NoticeEvent::Snapshotted { .. } => return None,
    })
}

fn channel_dto(channel: Channel) -> ChannelDTO {
    match channel {
        Channel::Bell => ChannelDTO::Bell,
        Channel::Mail => ChannelDTO::Mail,
    }
}

pub(crate) fn about_dto(about: &About) -> AboutDTO {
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
            about: Box::new(crate::publishing::about_dto(about)),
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

pub(crate) fn named(given: Role) -> &'static str {
    match given {
        Role::Owner => role::OWNER,
        Role::Author => role::AUTHOR,
        Role::Reader => role::READER,
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, Agent, AggregateContext, AggregateId, EventMetadata, Version};
    use messaging::RoutingKey;
    use notifications_contract::{DELIVERED, DISMISSED, NOT_DELIVERED, NOTED};
    use notifications_core::{Channel, Channels, KIND, ProjectLink};
    use time::OffsetDateTime;

    use super::*;

    fn recorded(event: NoticeEvent, is_snapshot: bool) -> Recorded<NoticeEvent> {
        Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from("notice_1".to_owned()),
                kind: KIND,
                version: Version::of(1),
                occurred_at: OffsetDateTime::UNIX_EPOCH,
                agent: Agent::System,
                context: AggregateContext::default(),
                is_snapshot,
            },
        }
    }

    #[test]
    fn a_noted_role_change_is_published_with_whom_it_is_for_and_who_changed_it() {
        // given: a noted role change
        let noted = recorded(
            NoticeEvent::Noted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell]),
                about: About::RoleChanged {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                    by: Some(AccountId::from("account_ada")),
                },
            },
            false,
        );

        // when: it is published
        let message = message_for(&noted).expect("a noted notice is published");

        // then: it lands on the noted key
        assert_eq!(
            message.routing,
            RoutingKey::parse(NOTED).expect("a declared key")
        );
        // and: tells whom it is for and who changed it
        assert_eq!(
            eventpublishing::published_in::<NoticeEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            NoticeEventDTO::Noted {
                account: Some("account_bo".to_owned()),
                about: AboutDTO::RoleChanged {
                    project: "project_1".to_owned(),
                    role: "author".to_owned(),
                    by: Some("account_ada".to_owned()),
                },
            }
        );
    }

    #[test]
    fn dismissing_is_published_and_a_snapshot_is_not() {
        // when: a dismissing is published
        let dismissed =
            message_for(&recorded(NoticeEvent::Dismissed, false)).expect("dismissing is published");
        // and: a snapshot is offered
        let snapshot = recorded(
            NoticeEvent::Snapshotted {
                recipient: Recipient::Account(AccountId::from("account_bo")),
                channels: Channels::from([Channel::Bell]),
                about: About::RoleChanged {
                    project: ProjectLink::from("project_1"),
                    role: Role::Reader,
                    by: None,
                },
                noted_at: OffsetDateTime::UNIX_EPOCH,
                dismissed_at: Some(OffsetDateTime::UNIX_EPOCH),
                deliveries: Default::default(),
            },
            true,
        );

        // then: the dismissing lands on the dismissed key
        assert_eq!(
            dismissed.routing,
            RoutingKey::parse(DISMISSED).expect("a declared key")
        );
        // and: the snapshot is not published
        assert!(message_for(&snapshot).is_none());
    }

    #[test]
    fn whether_a_notice_went_out_by_a_channel_is_published_with_the_channel() {
        // when: a mail sent and one that could not be are published
        let mailed = message_for(&recorded(
            NoticeEvent::Delivered {
                channel: Channel::Mail,
            },
            false,
        ))
        .expect("a delivery is published");
        let not_mailed = message_for(&recorded(
            NoticeEvent::NotDelivered {
                channel: Channel::Mail,
            },
            false,
        ))
        .expect("a delivery that failed is published");

        // then: each lands on its own key
        assert_eq!(
            (mailed.routing.clone(), not_mailed.routing),
            (
                RoutingKey::parse(DELIVERED).expect("a declared key"),
                RoutingKey::parse(NOT_DELIVERED).expect("a declared key")
            )
        );
        // and: names the channel
        assert_eq!(
            eventpublishing::published_in::<NoticeEventDTO>(&mailed)
                .expect("the body reads back")
                .event
                .body,
            NoticeEventDTO::Delivered {
                channel: ChannelDTO::Mail
            }
        );
    }
}
