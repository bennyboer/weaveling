use eventsourcing::Recorded;
use messaging::Message;
use notifications_contract::{ChannelDTO, NoticeEventDTO};
use notifications_core::{Channel, NoticeEvent, Recipient, SettingsEvent};

pub fn message_for(happened: &Recorded<NoticeEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

/// An account's notification settings are not published: nothing outside notifications reads them.
pub fn settings_message_for(_happened: &Recorded<SettingsEvent>) -> Option<Message> {
    None
}

fn to_event_dto(event: &NoticeEvent) -> Option<NoticeEventDTO> {
    Some(match event {
        NoticeEvent::Noted {
            recipient, about, ..
        } => NoticeEventDTO::Noted {
            account: match recipient {
                Recipient::Account(account) => Some(account.to_string()),
                Recipient::Address { .. } => None,
            },
            about: notifications_wire::to_about_dto(about),
        },
        NoticeEvent::Dismissed => NoticeEventDTO::Dismissed,
        NoticeEvent::Delivered { channel } => NoticeEventDTO::Delivered {
            channel: channel_dto(*channel),
        },
        NoticeEvent::NotDelivered { channel } => NoticeEventDTO::NotDelivered {
            channel: channel_dto(*channel),
        },
        NoticeEvent::DeliveryClaimed { .. } | NoticeEvent::Snapshotted { .. } => return None,
    })
}

fn channel_dto(channel: Channel) -> ChannelDTO {
    match channel {
        Channel::Bell => ChannelDTO::Bell,
        Channel::Mail => ChannelDTO::Mail,
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, Agent, AggregateContext, AggregateId, EventMetadata, Version};
    use messaging::RoutingKey;
    use notifications_contract::{AboutDTO, DELIVERED, DISMISSED, NOT_DELIVERED, NOTED};
    use notifications_core::{About, Channel, Channels, KIND, ProjectLink, Role};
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
                claimed: Default::default(),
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
    fn claiming_a_delivery_is_not_published() {
        // given: a mail claimed before it is sent
        let claimed = recorded(
            NoticeEvent::DeliveryClaimed {
                channel: Channel::Mail,
            },
            false,
        );

        // then: nothing outside notifications hears of it
        assert!(message_for(&claimed).is_none());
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
