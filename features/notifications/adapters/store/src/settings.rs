use eventsourcing::Codec;
use notifications_core::{Channel, Channels, NoticeKind, SettingsEvent};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
enum StoredSettingsEvent {
    ChannelsChosen {
        kind: StoredKind,
        channels: Vec<StoredChannel>,
    },
    Snapshotted {
        chosen: Vec<StoredChoice>,
    },
}

#[derive(Serialize, Deserialize)]
struct StoredChoice {
    kind: StoredKind,
    channels: Vec<StoredChannel>,
}

#[derive(Serialize, Deserialize)]
enum StoredKind {
    Mentioned,
    FeedbackGiven,
    Replied,
    SharedWithYou,
    InvitedToProject,
    RoleChanged,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredChannel {
    Bell,
    Mail,
}

/// How the event store keeps an account's notification settings.
pub fn settings_codec() -> Codec<SettingsEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredSettingsEvent::from(event))
                .expect("stored settings are plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredSettingsEvent>(body)
                .ok()
                .map(SettingsEvent::from)
        },
    }
}

impl From<&SettingsEvent> for StoredSettingsEvent {
    fn from(event: &SettingsEvent) -> Self {
        match event {
            SettingsEvent::ChannelsChosen { kind, channels } => Self::ChannelsChosen {
                kind: StoredKind::from(*kind),
                channels: stored(channels),
            },
            SettingsEvent::Snapshotted { chosen } => Self::Snapshotted {
                chosen: chosen
                    .iter()
                    .map(|(kind, channels)| StoredChoice {
                        kind: StoredKind::from(*kind),
                        channels: stored(channels),
                    })
                    .collect(),
            },
        }
    }
}

impl From<StoredSettingsEvent> for SettingsEvent {
    fn from(stored: StoredSettingsEvent) -> Self {
        match stored {
            StoredSettingsEvent::ChannelsChosen { kind, channels } => Self::ChannelsChosen {
                kind: NoticeKind::from(kind),
                channels: read(channels),
            },
            StoredSettingsEvent::Snapshotted { chosen } => Self::Snapshotted {
                chosen: chosen
                    .into_iter()
                    .map(|choice| (NoticeKind::from(choice.kind), read(choice.channels)))
                    .collect(),
            },
        }
    }
}

pub(crate) fn stored(channels: &Channels) -> Vec<StoredChannel> {
    channels.iter().copied().map(StoredChannel::from).collect()
}

pub(crate) fn read(channels: Vec<StoredChannel>) -> Channels {
    channels.into_iter().map(Channel::from).collect()
}

/// The channel a notice kept before it carried channels reaches its account by: the bell, as every notice did.
pub(crate) fn by_bell() -> Vec<StoredChannel> {
    vec![StoredChannel::Bell]
}

impl From<NoticeKind> for StoredKind {
    fn from(kind: NoticeKind) -> Self {
        match kind {
            NoticeKind::Mentioned => Self::Mentioned,
            NoticeKind::FeedbackGiven => Self::FeedbackGiven,
            NoticeKind::Replied => Self::Replied,
            NoticeKind::SharedWithYou => Self::SharedWithYou,
            NoticeKind::InvitedToProject => Self::InvitedToProject,
            NoticeKind::RoleChanged => Self::RoleChanged,
        }
    }
}

impl From<StoredKind> for NoticeKind {
    fn from(stored: StoredKind) -> Self {
        match stored {
            StoredKind::Mentioned => Self::Mentioned,
            StoredKind::FeedbackGiven => Self::FeedbackGiven,
            StoredKind::Replied => Self::Replied,
            StoredKind::SharedWithYou => Self::SharedWithYou,
            StoredKind::InvitedToProject => Self::InvitedToProject,
            StoredKind::RoleChanged => Self::RoleChanged,
        }
    }
}

impl From<Channel> for StoredChannel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::Bell => Self::Bell,
            Channel::Mail => Self::Mail,
        }
    }
}

impl From<StoredChannel> for Channel {
    fn from(stored: StoredChannel) -> Self {
        match stored {
            StoredChannel::Bell => Self::Bell,
            StoredChannel::Mail => Self::Mail,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn round_trip(event: SettingsEvent) -> Option<SettingsEvent> {
        let codec = settings_codec();

        (codec.event)((codec.body)(&event))
    }

    #[test]
    fn every_settings_event_reads_back_as_it_was_written() {
        // given: every settings event, a choice of no channel among them
        for event in [
            SettingsEvent::ChannelsChosen {
                kind: NoticeKind::RoleChanged,
                channels: Channels::from([Channel::Bell, Channel::Mail]),
            },
            SettingsEvent::ChannelsChosen {
                kind: NoticeKind::Mentioned,
                channels: Channels::new(),
            },
            SettingsEvent::Snapshotted {
                chosen: BTreeMap::from([
                    (NoticeKind::SharedWithYou, Channels::from([Channel::Bell])),
                    (NoticeKind::Mentioned, Channels::new()),
                ]),
            },
        ] {
            // then: it reads back as it was written
            assert_eq!(round_trip(event.clone()), Some(event));
        }
    }

    #[test]
    fn what_is_no_settings_event_reads_as_nothing() {
        // expect: what is no settings event reads as nothing
        assert_eq!(
            (settings_codec().event)(serde_json::json!({ "Noted": {} })),
            None
        );
    }
}
