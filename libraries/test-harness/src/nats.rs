use std::env;

use async_nats::jetstream::{self, Context};
use futures_util::StreamExt;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

const NATS_URL: &str = "NATS_URL";
const DEFAULT_ADDRESS: &str = "nats://127.0.0.1:4222";
const PREFIX: &str = "fixture_";
const STALE_AFTER: Duration = Duration::hours(1);
const HEX_LENGTH: usize = 8;

/// The address of the NATS server the tests use, from `NATS_URL` or the one `compose.yaml` starts.
pub fn nats_address() -> String {
    env::var(NATS_URL).unwrap_or_else(|_| DEFAULT_ADDRESS.to_owned())
}

/// A root of its own on the test's NATS server, so each test has a stream nobody else publishes to.
/// Cleaned up: the stream is deleted when the test cleans up, and a stream left behind by a crashed test
/// is deleted by the next fixture an hour later.
pub struct NatsFixture {
    context: Context,
    root: String,
}

impl NatsFixture {
    pub async fn setup() -> Self {
        let client = async_nats::connect(nats_address())
            .await
            .expect("NATS should be reachable — try `docker compose up -d nats`");
        let context = jetstream::new(client);
        crate::nats::delete_stale(&context, OffsetDateTime::now_utc()).await;
        let hex = Uuid::new_v4().simple().to_string();

        Self {
            context,
            root: format!("{PREFIX}{}", &hex[..HEX_LENGTH]),
        }
    }

    pub fn address(&self) -> String {
        crate::nats::nats_address()
    }

    /// The root the test's subjects lie beneath, and the name of its stream.
    pub fn root(&self) -> &str {
        &self.root
    }

    pub fn context(&self) -> &Context {
        &self.context
    }

    pub async fn cleanup(self) {
        let _ = self.context.delete_stream(&self.root).await;
    }
}

async fn delete_stale(context: &Context, now: OffsetDateTime) {
    let mut streams = context.streams();
    let mut stale = Vec::new();
    while let Some(Ok(info)) = streams.next().await {
        if info.config.name.starts_with(PREFIX) && info.created < now - STALE_AFTER {
            stale.push(info.config.name);
        }
    }
    for name in stale {
        let _ = context.delete_stream(&name).await;
    }
}
