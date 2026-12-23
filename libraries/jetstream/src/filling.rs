use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chores::{Chore, ChoreLeases, ChoreLeasesError, Lease};
use clock::Clock;
use futures_util::StreamExt;
use time::OffsetDateTime;

use crate::JetStream;

/// The share of the stream's limit, in percent, past which the alarm is raised.
pub const ALARMED_PAST: u64 = 80;

/// How often the alarm looks at how full the stream is.
pub const LOOKED_AT_EVERY: Duration = Duration::from_secs(60);

/// How long the alarm waits before it is raised again while the stream stays filled past `ALARMED_PAST`.
pub const RAISED_AGAIN_AFTER: Duration = Duration::from_secs(60 * 60);

/// The lease the instance that raises the alarm takes, for as long as `RAISED_AGAIN_AFTER`.
pub const ALARM_LEASE: &str = "stream-alarm";

/// How many listeners the alarm names, those holding the most messages first.
const NAMED_AT_MOST: usize = 3;

/// The chore that looks at how full the stream is, and logs an error once it is filled past `ALARMED_PAST` percent of its limit.
/// The error names the listeners whose consumers hold the most messages,
/// as one of them has most likely stopped taking its messages.
/// It is logged again every `RAISED_AGAIN_AFTER` while the stream stays that full,
/// and once it is no longer, that is logged too.
/// Whoever raises the alarm takes `ALARM_LEASE`, so of all instances only one logs it.
/// A full stream refuses what is published, so the outbox keeps it until there is room again.
pub struct FillingAlarm {
    jetstream: JetStream,
    leases: Arc<dyn ChoreLeases>,
    clock: Arc<dyn Clock>,
}

impl FillingAlarm {
    pub fn new(jetstream: JetStream, leases: Arc<dyn ChoreLeases>, clock: Arc<dyn Clock>) -> Self {
        Self {
            jetstream,
            leases,
            clock,
        }
    }

    pub(crate) async fn filled(&self) -> Result<Filled, async_nats::Error> {
        let mut stream = self
            .jetstream
            .context()
            .get_stream(self.jetstream.stream_name())
            .await?;
        let info = stream.info().await?;

        Ok(Filled {
            bytes: info.state.bytes,
            limit: u64::try_from(info.config.max_bytes).unwrap_or(0),
        })
    }

    /// The listeners whose consumers hold the most messages, with how many each holds.
    pub(crate) async fn fullest(&self) -> Result<String, async_nats::Error> {
        let stream = self
            .jetstream
            .context()
            .get_stream(self.jetstream.stream_name())
            .await?;
        let mut consumers = stream.consumers();
        let mut holding = Vec::new();
        while let Some(consumer) = consumers.next().await {
            let consumer = consumer?;
            let held = consumer
                .num_pending
                .saturating_add(u64::try_from(consumer.num_ack_pending).unwrap_or(u64::MAX));
            if held > 0 {
                holding.push((consumer.name, held));
            }
        }
        holding.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));

        Ok(holding
            .into_iter()
            .take(NAMED_AT_MOST)
            .map(|(name, held)| format!("{name} holds {held}"))
            .collect::<Vec<_>>()
            .join(", "))
    }
}

/// How full the stream is, against its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Filled {
    pub(crate) bytes: u64,
    pub(crate) limit: u64,
}

impl Filled {
    fn percent(&self) -> u64 {
        if self.limit == 0 {
            return 0;
        }

        self.bytes.saturating_mul(100) / self.limit
    }

    fn past_alarm(&self) -> bool {
        self.limit > 0 && self.bytes.saturating_mul(100) > self.limit.saturating_mul(ALARMED_PAST)
    }
}

/// What the alarm tells after a look at the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Told {
    Nothing,
    Raised,
    Calmed,
}

/// What the alarm tells of the stream filled so, now.
/// It is raised by whoever takes `ALARM_LEASE`, and calmed by whoever hands it back.
/// The lease is kept after it runs out until the stream has room again, so calming is told once.
pub(crate) async fn told(
    filled: &Filled,
    leases: &dyn ChoreLeases,
    now: OffsetDateTime,
) -> Result<Told, ChoreLeasesError> {
    if filled.past_alarm() {
        return Ok(
            match leases
                .take(ALARM_LEASE, now, now + RAISED_AGAIN_AFTER)
                .await?
            {
                Lease::Taken => Told::Raised,
                Lease::HeldUntil(_) => Told::Nothing,
            },
        );
    }

    Ok(if leases.hand_back(ALARM_LEASE).await? {
        Told::Calmed
    } else {
        Told::Nothing
    })
}

#[async_trait]
impl Chore for FillingAlarm {
    fn named(&self) -> &'static str {
        "watch-how-full-the-stream-is"
    }

    fn every(&self) -> Duration {
        LOOKED_AT_EVERY
    }

    async fn carry_out(&self) -> Result<u64, Box<dyn Error + Send + Sync>> {
        let filled = self.filled().await?;
        match told(&filled, self.leases.as_ref(), self.clock.now()).await? {
            Told::Nothing => {}
            Told::Raised => {
                let fullest = self.fullest().await.unwrap_or_else(|why| why.to_string());
                tracing::error!(
                    stream = %self.jetstream.stream_name(),
                    percent = filled.percent(),
                    bytes = filled.bytes,
                    limit = filled.limit,
                    fullest = %fullest,
                    "the stream is filled past {ALARMED_PAST}% of its limit, so a listener may have stopped taking its messages; once it is full, nothing more is published"
                );
            }
            Told::Calmed => tracing::info!(
                stream = %self.jetstream.stream_name(),
                percent = filled.percent(),
                "the stream is no longer filled past {ALARMED_PAST}% of its limit"
            ),
        }

        Ok(0)
    }
}
