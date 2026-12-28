use std::sync::Arc;

use outbox::{Cadence, Outbox, RelayTask};
use runtime::Task;
use tokio::sync::watch;

/// A feature's outbox, with the feature's name, which labels what is measured of it.
#[derive(Clone)]
pub struct NamedOutbox {
    pub feature: &'static str,
    pub outbox: Arc<dyn Outbox>,
}

pub struct Relays {
    running: Vec<RelayTask>,
    stopping: watch::Sender<bool>,
    consuming: Task<()>,
}

impl Relays {
    /// Starts a relay for each outbox, and the listeners' consumers that `consuming` runs until stopped.
    pub fn started<F>(
        outboxes: Vec<NamedOutbox>,
        consuming: impl FnOnce(watch::Receiver<bool>) -> F,
        cadence: Cadence,
    ) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let running: Vec<RelayTask> = outboxes
            .into_iter()
            .map(|named| RelayTask::started(named.feature, named.outbox, cadence))
            .collect();
        let (stopping, stopped) = watch::channel(false);

        tracing::info!(relays = running.len(), "started the outbox relays");

        Self {
            running,
            stopping,
            consuming: runtime::spawn(consuming(stopped)),
        }
    }

    pub async fn stop(self) {
        let _ = self.stopping.send(true);
        let _ = self.consuming.await;

        for relay in self.running {
            relay.stop().await;
        }
    }
}
