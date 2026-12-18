use std::collections::{BTreeMap, BTreeSet};

use eventsourcing::{Agent, Aggregate, AggregateType, Event, EventMetadata, EventName, Version};
use thiserror::Error;

pub const SETTINGS_KIND: AggregateType = AggregateType::of("notification-settings");

const CHANNELS_CHOSEN: EventName = EventName::of("CHANNELS_CHOSEN");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

/// A kind of notice an account chooses the channels of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoticeKind {
    Mentioned,
    FeedbackGiven,
    Replied,
    SharedWithYou,
    InvitedToProject,
    RoleChanged,
}

/// A channel a notice reaches its account by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel {
    Bell,
    Mail,
}

impl Channel {
    /// Whether a notice reaches its account by this channel as it is noted, with nothing to send:
    /// the bell lists it from then on, while mail is sent afterwards and may fail.
    pub fn is_delivered_on_note(self) -> bool {
        match self {
            Self::Bell => true,
            Self::Mail => false,
        }
    }
}

/// The channels chosen for one kind of notice; none to be told it no more.
pub type Channels = BTreeSet<Channel>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SettingsError {
    #[error("this kind of notice does not come by that channel")]
    ChannelNotOffered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsCommand {
    Choose {
        kind: NoticeKind,
        channels: Channels,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsEvent {
    ChannelsChosen {
        kind: NoticeKind,
        channels: Channels,
    },
    Snapshotted {
        chosen: BTreeMap<NoticeKind, Channels>,
    },
}

/// How an account hears of each kind of notice, one for each account, named by the account's id.
/// It holds only what the account chose; a kind never chosen reaches it by the channels every account starts with.
/// Personal data: none beyond what the account chose.
/// Kept so each account hears of notices the way it chose.
/// Cleaned up: `forget-notices-of-deleted-account` forgets it, events and all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationSettings {
    chosen: BTreeMap<NoticeKind, Channels>,
}

impl NoticeKind {
    pub const ALL: [NoticeKind; 6] = [
        NoticeKind::Mentioned,
        NoticeKind::FeedbackGiven,
        NoticeKind::Replied,
        NoticeKind::SharedWithYou,
        NoticeKind::InvitedToProject,
        NoticeKind::RoleChanged,
    ];

    /// The channels every account starts with for this kind:
    /// mentions, feedback and replies on what it watches and what is shared with it by the bell and by mail,
    /// an invitation into a project by mail, and a changed role by the bell.
    pub fn starting_channels(self) -> Channels {
        match self {
            Self::Mentioned | Self::FeedbackGiven | Self::Replied | Self::SharedWithYou => {
                Channels::from([Channel::Bell, Channel::Mail])
            }
            Self::InvitedToProject => Channels::from([Channel::Mail]),
            Self::RoleChanged => Channels::from([Channel::Bell]),
        }
    }

    /// The channels an account may choose for this kind.
    /// An invitation into a project always waits in the bell to be answered,
    /// so it can only be mailed or not.
    pub fn offered_channels(self) -> Channels {
        match self {
            Self::InvitedToProject => Channels::from([Channel::Mail]),
            Self::Mentioned
            | Self::FeedbackGiven
            | Self::Replied
            | Self::SharedWithYou
            | Self::RoleChanged => Channels::from([Channel::Bell, Channel::Mail]),
        }
    }

    /// Checks that the kind comes by each channel chosen.
    pub fn assert_offered(self, channels: &Channels) -> Result<(), SettingsError> {
        if !channels.is_subset(&self.offered_channels()) {
            return Err(SettingsError::ChannelNotOffered);
        }

        Ok(())
    }
}

impl NotificationSettings {
    /// The settings of an account that never chose anything.
    pub fn starting() -> Self {
        Self::default()
    }

    /// The channels a kind of notice reaches the account by: as chosen, or as every account starts.
    pub fn channels_for(&self, kind: NoticeKind) -> Channels {
        self.chosen
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| kind.starting_channels())
    }
}

impl Event for SettingsEvent {
    fn name(&self) -> EventName {
        match self {
            Self::ChannelsChosen { .. } => CHANNELS_CHOSEN,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for NotificationSettings {
    type Command = SettingsCommand;
    type Event = SettingsEvent;
    type Error = SettingsError;

    const KIND: AggregateType = SETTINGS_KIND;

    fn begin(command: SettingsCommand, agent: &Agent) -> Result<Vec<SettingsEvent>, SettingsError> {
        Self::starting().decide(command, agent)
    }

    fn from_first(event: &SettingsEvent, metadata: &EventMetadata) -> Option<Self> {
        let mut settings = Self::starting();
        settings.apply(event, metadata);

        Some(settings)
    }

    fn decide(
        &self,
        command: SettingsCommand,
        _agent: &Agent,
    ) -> Result<Vec<SettingsEvent>, SettingsError> {
        match command {
            SettingsCommand::Choose { kind, channels } => {
                kind.assert_offered(&channels)?;
                if self.channels_for(kind) == channels {
                    return Ok(Vec::new());
                }

                Ok(vec![SettingsEvent::ChannelsChosen { kind, channels }])
            }
        }
    }

    fn apply(&mut self, event: &SettingsEvent, _metadata: &EventMetadata) {
        match event {
            SettingsEvent::ChannelsChosen { kind, channels } => {
                self.chosen.insert(*kind, channels.clone());
            }
            SettingsEvent::Snapshotted { chosen } => self.chosen = chosen.clone(),
        }
    }

    fn snapshot(&self) -> SettingsEvent {
        SettingsEvent::Snapshotted {
            chosen: self.chosen.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, AggregateContext, AggregateId};

    use super::*;

    fn ada() -> Agent {
        Agent::Account(AccountId::from("account_ada"))
    }

    fn at() -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("account_ada".to_owned()),
            kind: SETTINGS_KIND,
            version: Version::of(1),
            occurred_at: clock::at(1_000),
            agent: ada(),
            context: AggregateContext::default(),
            is_snapshot: false,
        }
    }

    fn choosing(kind: NoticeKind, channels: &[Channel]) -> SettingsCommand {
        SettingsCommand::Choose {
            kind,
            channels: channels.iter().copied().collect(),
        }
    }

    fn chosen(kind: NoticeKind, channels: &[Channel]) -> SettingsEvent {
        SettingsEvent::ChannelsChosen {
            kind,
            channels: channels.iter().copied().collect(),
        }
    }

    #[test]
    fn an_account_that_chose_nothing_hears_of_each_kind_as_every_account_starts() {
        // given: settings never chosen
        let settings = NotificationSettings::starting();

        // then: mentions, feedback and replies on what is watched and what is shared come by bell and mail,
        // an invitation by mail, and a changed role by bell
        assert_eq!(
            NoticeKind::ALL.map(|kind| settings.channels_for(kind)),
            [
                Channels::from([Channel::Bell, Channel::Mail]),
                Channels::from([Channel::Bell, Channel::Mail]),
                Channels::from([Channel::Bell, Channel::Mail]),
                Channels::from([Channel::Bell, Channel::Mail]),
                Channels::from([Channel::Mail]),
                Channels::from([Channel::Bell]),
            ]
        );
    }

    #[test]
    fn an_invitation_into_a_project_is_mailed_or_not_but_never_chosen_for_the_bell() {
        // given: settings never chosen
        let settings = NotificationSettings::starting();

        // expect: the bell is refused for an invitation, alone or with mail
        for channels in [&[Channel::Bell][..], &[Channel::Bell, Channel::Mail]] {
            assert_eq!(
                settings.decide(choosing(NoticeKind::InvitedToProject, channels), &ada()),
                Err(SettingsError::ChannelNotOffered)
            );
        }
        // and: nothing at all is chosen
        assert_eq!(
            settings.decide(choosing(NoticeKind::InvitedToProject, &[]), &ada()),
            Ok(vec![chosen(NoticeKind::InvitedToProject, &[])])
        );
        // and: the bell is still chosen for any other kind
        assert!(
            settings
                .decide(
                    choosing(NoticeKind::RoleChanged, &[Channel::Bell, Channel::Mail]),
                    &ada()
                )
                .is_ok()
        );
    }

    #[test]
    fn channels_chosen_for_one_kind_leave_the_others_as_they_start() {
        // given: ada chose mail alone for changed roles
        let event = chosen(NoticeKind::RoleChanged, &[Channel::Mail]);
        assert_eq!(
            NotificationSettings::begin(
                choosing(NoticeKind::RoleChanged, &[Channel::Mail]),
                &ada()
            ),
            Ok(vec![event.clone()])
        );
        let settings =
            NotificationSettings::from_first(&event, &at()).expect("settings begin with a choice");

        // then: changed roles come by mail
        assert_eq!(
            settings.channels_for(NoticeKind::RoleChanged),
            Channels::from([Channel::Mail])
        );
        // and: mentions still come as they start
        assert_eq!(
            settings.channels_for(NoticeKind::Mentioned),
            NoticeKind::Mentioned.starting_channels()
        );
    }

    #[test]
    fn no_channel_chosen_tells_a_kind_no_more() {
        // given: ada chose no channel for mentions
        let mut settings = NotificationSettings::starting();
        settings.apply(&chosen(NoticeKind::Mentioned, &[]), &at());

        // then: mentions reach her by nothing
        assert!(settings.channels_for(NoticeKind::Mentioned).is_empty());
    }

    #[test]
    fn choosing_the_channels_a_kind_already_has_changes_nothing() {
        // given: ada chose bell and mail for changed roles
        let mut settings = NotificationSettings::starting();
        settings.apply(
            &chosen(NoticeKind::RoleChanged, &[Channel::Bell, Channel::Mail]),
            &at(),
        );

        // when: she chooses them again, and mentions as they start
        let again = settings.decide(
            choosing(NoticeKind::RoleChanged, &[Channel::Mail, Channel::Bell]),
            &ada(),
        );
        let as_started = settings.decide(
            choosing(NoticeKind::Mentioned, &[Channel::Bell, Channel::Mail]),
            &ada(),
        );

        // then: neither is told
        assert_eq!(again, Ok(Vec::new()));
        assert_eq!(as_started, Ok(Vec::new()));
    }

    #[test]
    fn settings_are_rebuilt_from_their_snapshot() {
        // given: ada chose mail for changed roles and nothing for mentions
        let mut settings = NotificationSettings::starting();
        settings.apply(&chosen(NoticeKind::RoleChanged, &[Channel::Mail]), &at());
        settings.apply(&chosen(NoticeKind::Mentioned, &[]), &at());

        // when: they are rebuilt from their snapshot
        let rebuilt = NotificationSettings::from_first(&settings.snapshot(), &at())
            .expect("a snapshot begins settings");

        // then: they are as they were
        assert_eq!(rebuilt, settings);
    }
}
