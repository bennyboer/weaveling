use std::sync::Arc;

use outbox::{Cadence, Outbox, RelayTask};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub struct Relays {
    running: Vec<RelayTask>,
    stopping: watch::Sender<bool>,
    consuming: JoinHandle<()>,
}

impl Relays {
    /// Starts a relay for each outbox, and the listeners' consumers that `consuming` runs until stopped.
    pub fn started<F>(
        outboxes: Vec<Arc<dyn Outbox>>,
        consuming: impl FnOnce(watch::Receiver<bool>) -> F,
        cadence: Cadence,
    ) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let running: Vec<RelayTask> = outboxes
            .into_iter()
            .map(|outbox| RelayTask::started(outbox, cadence))
            .collect();
        let (stopping, stopped) = watch::channel(false);

        tracing::info!(relays = running.len(), "started the outbox relays");

        Self {
            running,
            stopping,
            consuming: tokio::spawn(consuming(stopped)),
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
