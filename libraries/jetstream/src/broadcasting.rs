use async_nats::Client;
use async_trait::async_trait;
use futures_util::StreamExt;
use messaging::{Broadcasting, Heard, Topic, Unheard};
use tokio::sync::mpsc::{self, Sender};

use crate::JetStream;

const WAITING_AT_MOST: usize = 1_024;

/// Broadcasts over plain NATS on `broadcast.<root>.<topic>`, so every instance connected to the server hears it.
/// The subject lies outside the stream, so nothing broadcast is kept, and no listener hears it.
/// What is broadcast is sent in order, one after another. While the server is out of reach,
/// up to `WAITING_AT_MOST` wait to be sent, and what comes beyond is lost.
pub struct NatsBroadcasting {
    client: Client,
    root: String,
    sending: Sender<(String, Vec<u8>)>,
}

impl NatsBroadcasting {
    pub fn new(jetstream: &JetStream) -> Self {
        let client = jetstream.context().client();
        let (sending, mut to_send) = mpsc::channel::<(String, Vec<u8>)>(WAITING_AT_MOST);
        let publishing = client.clone();
        tokio::spawn(async move {
            while let Some((subject, told)) = to_send.recv().await {
                if let Err(why) = publishing.publish(subject, told.into()).await {
                    tracing::warn!(error = %why, "what was broadcast could not be sent, so it is lost");
                }
            }
        });

        Self {
            client,
            root: jetstream.stream_name().to_owned(),
            sending,
        }
    }

    fn subject(&self, topic: Topic) -> String {
        format!("broadcast.{}.{topic}", self.root)
    }
}

#[async_trait]
impl Broadcasting for NatsBroadcasting {
    fn broadcast(&self, topic: Topic, told: Vec<u8>) {
        if self.sending.try_send((self.subject(topic), told)).is_err() {
            tracing::warn!(%topic, "too much waits to be broadcast, so this is lost");
        }
    }

    async fn hear(&self, topic: Topic) -> Result<Heard, Unheard> {
        let heard = self
            .client
            .subscribe(self.subject(topic))
            .await
            .map_err(|why| Unheard::because(topic, why))?;
        self.client
            .flush()
            .await
            .map_err(|why| Unheard::because(topic, why))?;

        Ok(Heard::from_stream(
            heard.map(|message| message.payload.to_vec()),
        ))
    }
}
