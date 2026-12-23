use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::JetStream;

/// The share of the stream's limit, in percent, past which the alarm is raised.
pub const ALARMED_PAST: u64 = 80;

/// How often the alarm looks at how full the stream is.
pub const LOOKED_AT_EVERY: Duration = Duration::from_secs(60);

/// How long the alarm waits before it is raised again while the stream stays filled past `ALARMED_PAST`.
pub const RAISED_AGAIN_AFTER: Duration = Duration::from_secs(60 * 60);

/// How many listeners the alarm names, those holding the most messages first.
const NAMED_AT_MOST: usize = 3;

/// Looks at how full the stream is, and logs an error once it is filled past `ALARMED_PAST` percent of its limit.
/// The error names the listeners whose consumers hold the most messages,
/// as one of them has most likely stopped taking its messages.
/// It is logged again every `RAISED_AGAIN_AFTER` while the stream stays that full,
/// and once it is no longer, that is logged too.
/// A full stream refuses what is published, so the outbox keeps it until there is room again.
pub struct FillingAlarm {
    jetstream: JetStream,
    look_every: Duration,
    again_after: Duration,
}

impl FillingAlarm {
    pub fn new(jetstream: JetStream) -> Self {
        Self {
            jetstream,
            look_every: LOOKED_AT_EVERY,
            again_after: RAISED_AGAIN_AFTER,
        }
    }

    /// Looks at the stream every so often until stopped.
    pub async fn run(self, mut stopped: watch::Receiver<bool>) {
        let mut alarm = Alarm::default();
        loop {
            tokio::select! {
                _ = stopped.changed() => return,
                () = tokio::time::sleep(self.look_every) => {}
            }
            let filled = match self.filled().await {
                Ok(filled) => filled,
                Err(why) => {
                    tracing::warn!(error = %why, "how full the stream is could not be found out");
                    continue;
                }
            };
            match alarm.told(&filled, Instant::now(), self.again_after) {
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

/// When the alarm was last raised, while the stream stays filled past `ALARMED_PAST`.
#[derive(Debug, Default)]
pub(crate) struct Alarm {
    raised_at: Option<Instant>,
}

impl Alarm {
    pub(crate) fn told(&mut self, filled: &Filled, now: Instant, again_after: Duration) -> Told {
        match (filled.past_alarm(), self.raised_at) {
            (true, Some(raised_at)) if now.duration_since(raised_at) < again_after => Told::Nothing,
            (true, _) => {
                self.raised_at = Some(now);
                Told::Raised
            }
            (false, Some(_)) => {
                self.raised_at = None;
                Told::Calmed
            }
            (false, None) => Told::Nothing,
        }
    }
}
