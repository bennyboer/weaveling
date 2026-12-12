use std::convert::Infallible;

use eventsourcing::{Agent, Aggregate, AggregateType, Event, EventMetadata, EventName, Version};

pub const UNSUBSCRIPTION_KIND: AggregateType = AggregateType::of("unsubscription");

const UNSUBSCRIBED: EventName = EventName::of("UNSUBSCRIBED");
const RESUBSCRIBED: EventName = EventName::of("RESUBSCRIBED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsubscriptionCommand {
    Unsubscribe,
    Resubscribe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsubscriptionEvent {
    Unsubscribed,
    Resubscribed,
    Snapshotted { unsubscribed: bool },
}

/// Whether an address gets mail from the instance.
/// There is one for each address that ever unsubscribed, named by the address's digest.
/// Personal data: the address's digest, never the address itself.
/// Kept so that mail to the address stays stopped, and to show when it was stopped.
/// Cleaned up: not yet.
// TODO G11d: a chore forgets an unsubscription 90 days after it was resubscribed
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unsubscription {
    unsubscribed: bool,
}

impl Unsubscription {
    pub fn is_unsubscribed(self) -> bool {
        self.unsubscribed
    }
}

impl Event for UnsubscriptionEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Unsubscribed => UNSUBSCRIBED,
            Self::Resubscribed => RESUBSCRIBED,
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

impl Aggregate for Unsubscription {
    type Command = UnsubscriptionCommand;
    type Event = UnsubscriptionEvent;
    type Error = Infallible;

    const KIND: AggregateType = UNSUBSCRIPTION_KIND;

    fn begin(
        command: UnsubscriptionCommand,
        agent: &Agent,
    ) -> Result<Vec<UnsubscriptionEvent>, Infallible> {
        Self::default().decide(command, agent)
    }

    fn from_first(event: &UnsubscriptionEvent, metadata: &EventMetadata) -> Option<Self> {
        let mut unsubscription = Self::default();
        unsubscription.apply(event, metadata);

        Some(unsubscription)
    }

    fn decide(
        &self,
        command: UnsubscriptionCommand,
        _agent: &Agent,
    ) -> Result<Vec<UnsubscriptionEvent>, Infallible> {
        match (command, self.unsubscribed) {
            (UnsubscriptionCommand::Unsubscribe, false) => {
                Ok(vec![UnsubscriptionEvent::Unsubscribed])
            }
            (UnsubscriptionCommand::Resubscribe, true) => {
                Ok(vec![UnsubscriptionEvent::Resubscribed])
            }
            (UnsubscriptionCommand::Unsubscribe, true)
            | (UnsubscriptionCommand::Resubscribe, false) => Ok(Vec::new()),
        }
    }

    fn apply(&mut self, event: &UnsubscriptionEvent, _metadata: &EventMetadata) {
        self.unsubscribed = match event {
            UnsubscriptionEvent::Unsubscribed => true,
            UnsubscriptionEvent::Resubscribed => false,
            UnsubscriptionEvent::Snapshotted { unsubscribed } => *unsubscribed,
        };
    }

    fn snapshot(&self) -> UnsubscriptionEvent {
        UnsubscriptionEvent::Snapshotted {
            unsubscribed: self.unsubscribed,
        }
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AggregateContext, AggregateId};

    use super::*;

    fn at() -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("digest_ada".to_owned()),
            kind: UNSUBSCRIPTION_KIND,
            version: Version::of(1),
            occurred_at: clock::at(1_000),
            agent: Agent::System,
            context: AggregateContext::default(),
            is_snapshot: false,
        }
    }

    fn after(events: &[UnsubscriptionEvent]) -> Unsubscription {
        let mut unsubscription = Unsubscription::default();
        for event in events {
            unsubscription.apply(event, &at());
        }

        unsubscription
    }

    #[test]
    fn an_address_unsubscribes_and_resubscribes() {
        // given: an address never unsubscribed
        let never = Unsubscription::default();

        // when: it unsubscribes
        let unsubscribing =
            Unsubscription::begin(UnsubscriptionCommand::Unsubscribe, &Agent::System);

        // then: it is unsubscribed
        assert_eq!(unsubscribing, Ok(vec![UnsubscriptionEvent::Unsubscribed]));
        assert!(!never.is_unsubscribed());
        assert!(after(&[UnsubscriptionEvent::Unsubscribed]).is_unsubscribed());

        // when: it resubscribes
        let resubscribing = after(&[UnsubscriptionEvent::Unsubscribed])
            .decide(UnsubscriptionCommand::Resubscribe, &Agent::System);

        // then: it gets mail again
        assert_eq!(resubscribing, Ok(vec![UnsubscriptionEvent::Resubscribed]));
        assert!(
            !after(&[
                UnsubscriptionEvent::Unsubscribed,
                UnsubscriptionEvent::Resubscribed
            ])
            .is_unsubscribed()
        );
    }

    #[test]
    fn asking_for_what_already_holds_records_nothing() {
        // given: an address unsubscribed, and one never unsubscribed
        let unsubscribed = after(&[UnsubscriptionEvent::Unsubscribed]);

        // expect: unsubscribing again records nothing
        assert_eq!(
            unsubscribed.decide(UnsubscriptionCommand::Unsubscribe, &Agent::System),
            Ok(Vec::new())
        );
        // and: resubscribing one never unsubscribed records nothing either
        assert_eq!(
            Unsubscription::begin(UnsubscriptionCommand::Resubscribe, &Agent::System),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_snapshot_keeps_whether_the_address_is_unsubscribed() {
        // given: an address unsubscribed
        let unsubscribed = after(&[UnsubscriptionEvent::Unsubscribed]);

        // expect: its snapshot gives it back
        assert_eq!(after(&[unsubscribed.snapshot()]), unsubscribed);
    }
}
