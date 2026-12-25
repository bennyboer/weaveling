use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use crate::aggregate::{AggregateId, AggregateType};
use crate::codec::Codec;
use crate::context::AggregateContext;
use crate::event::Recorded;
use crate::memory::store::Streams;
use crate::metadata::EventMetadata;
use crate::version::Version;

/// An event store kept in memory, as a part of a snapshot.
/// Each event is written through the codec, as a database would keep it.
pub struct SnapshottedEvents<E> {
    pub(super) streams: Arc<RwLock<Streams<E>>>,
    pub(super) codec: Codec<E>,
    pub(super) kinds: Vec<AggregateType>,
}

#[derive(Serialize, Deserialize)]
struct Written {
    aggregate: String,
    kind: String,
    version: u64,
    agent: String,
    occurred_at: i64,
    is_snapshot: bool,
    context: Value,
    body: Value,
}

impl<E> Snapshotted for SnapshottedEvents<E>
where
    E: Send + Sync,
{
    fn held(&self) -> Value {
        let streams = self.streams.read().expect("event store lock poisoned");
        let mut keys: Vec<_> = streams.keys().collect();
        keys.sort_by_key(|(aggregate, kind)| (kind.as_str(), aggregate.as_str()));
        let written: Vec<Written> = keys
            .into_iter()
            .flat_map(|key| &streams[key])
            .map(|recorded| self.written(recorded))
            .collect();

        serde_json::to_value(written).expect("written events are plain data")
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = serde_json::from_value(held).map_err(|error| Unreadable {
            why: error.to_string(),
        })?;
        let mut streams = Streams::new();
        for each in written {
            let recorded = self.recorded(each)?;
            streams
                .entry((recorded.metadata.aggregate.clone(), recorded.metadata.kind))
                .or_default()
                .push(recorded);
        }
        *self.streams.write().expect("event store lock poisoned") = streams;

        Ok(())
    }
}

impl<E> SnapshottedEvents<E> {
    fn written(&self, recorded: &Recorded<E>) -> Written {
        let metadata = &recorded.metadata;

        Written {
            aggregate: metadata.aggregate.as_str().to_owned(),
            kind: metadata.kind.as_str().to_owned(),
            version: metadata.version.count(),
            agent: crate::stored_agent::encode(&metadata.agent),
            occurred_at: clock::in_microseconds(metadata.occurred_at),
            is_snapshot: metadata.is_snapshot,
            context: metadata.context.written(),
            body: (self.codec.body)(&recorded.event),
        }
    }

    fn recorded(&self, written: Written) -> Result<Recorded<E>, Unreadable> {
        let unreadable = |why: &str| Unreadable {
            why: format!(
                "version {} of {} {} {why}",
                written.version, written.kind, written.aggregate
            ),
        };
        let kind = self
            .kinds
            .iter()
            .copied()
            .find(|kind| kind.as_str() == written.kind)
            .ok_or_else(|| unreadable("is of a kind this store does not keep"))?;
        let occurred_at = clock::from_microseconds(written.occurred_at)
            .ok_or_else(|| unreadable("happened at no moment there is"))?;
        let context = AggregateContext::read(&written.context)
            .ok_or_else(|| unreadable("keeps a context that is no context"))?;
        let event = (self.codec.event)(written.body.clone())
            .ok_or_else(|| unreadable("was written in a shape nothing can read"))?;

        Ok(Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from(written.aggregate),
                kind,
                version: Version::of(written.version),
                agent: crate::stored_agent::decode(&written.agent),
                occurred_at,
                is_snapshot: written.is_snapshot,
                context,
            },
        })
    }
}
