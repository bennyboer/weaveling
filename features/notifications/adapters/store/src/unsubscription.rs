use eventsourcing::Codec;
use notifications_core::UnsubscriptionEvent;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
enum StoredUnsubscriptionEvent {
    Unsubscribed,
    Resubscribed,
    Snapshotted { unsubscribed: bool },
}

/// How the event store keeps an address's unsubscription.
pub fn unsubscription_codec() -> Codec<UnsubscriptionEvent> {
    Codec {
        body: |event| {
            serde_json::to_value(StoredUnsubscriptionEvent::from(*event))
                .expect("a stored unsubscription is plain data and cannot fail to serialize")
        },
        event: |body| {
            serde_json::from_value::<StoredUnsubscriptionEvent>(body)
                .ok()
                .map(UnsubscriptionEvent::from)
        },
    }
}

impl From<UnsubscriptionEvent> for StoredUnsubscriptionEvent {
    fn from(event: UnsubscriptionEvent) -> Self {
        match event {
            UnsubscriptionEvent::Unsubscribed => Self::Unsubscribed,
            UnsubscriptionEvent::Resubscribed => Self::Resubscribed,
            UnsubscriptionEvent::Snapshotted { unsubscribed } => Self::Snapshotted { unsubscribed },
        }
    }
}

impl From<StoredUnsubscriptionEvent> for UnsubscriptionEvent {
    fn from(stored: StoredUnsubscriptionEvent) -> Self {
        match stored {
            StoredUnsubscriptionEvent::Unsubscribed => Self::Unsubscribed,
            StoredUnsubscriptionEvent::Resubscribed => Self::Resubscribed,
            StoredUnsubscriptionEvent::Snapshotted { unsubscribed } => {
                Self::Snapshotted { unsubscribed }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unsubscription_event_reads_back_as_it_was_written() {
        // given: every unsubscription event
        let codec = unsubscription_codec();
        for event in [
            UnsubscriptionEvent::Unsubscribed,
            UnsubscriptionEvent::Resubscribed,
            UnsubscriptionEvent::Snapshotted { unsubscribed: true },
            UnsubscriptionEvent::Snapshotted {
                unsubscribed: false,
            },
        ] {
            // then: it reads back as it was written
            assert_eq!((codec.event)((codec.body)(&event)), Some(event));
        }
    }

    #[test]
    fn what_is_no_unsubscription_event_reads_as_nothing() {
        // expect: what is no unsubscription event reads as nothing
        assert_eq!(
            (unsubscription_codec().event)(serde_json::json!({ "Noted": {} })),
            None
        );
    }
}
