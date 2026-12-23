use std::fmt::{self, Display, Formatter};

use jetstream::{JetStream, JetStreamError, ROOT};
use thiserror::Error;

use super::{Setting, Settings};
use crate::Messages;

pub const WEAVELING_TRANSPORT: &str = "WEAVELING_TRANSPORT";
pub const WEAVELING_NATS_URL: &str = "WEAVELING_NATS_URL";
pub const WEAVELING_NATS_ROOT: &str = "WEAVELING_NATS_ROOT";

/// How the features' messages travel between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// In the same place the work is kept: in memory, in SQLite or in PostgreSQL.
    Database,
    /// Through NATS JetStream, on a stream named after the root.
    Nats { address: String, root: String },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableTransport {
    #[error("{0}; set it to 'database' or 'nats'")]
    Unknown(Setting),
    #[error(
        "{0} is 'nats', so set {WEAVELING_NATS_URL} or messaging.nats_url to the NATS server, such as nats://127.0.0.1:4222"
    )]
    NoServer(String),
    #[error(
        "{0} is set, but the messages travel in the database; set the transport to 'nats' or leave {0} out"
    )]
    NatsUnused(String),
}

impl Settings {
    /// How the features' messages travel: in the database unless told otherwise.
    /// The NATS server and root are only read with the transport `nats`,
    /// and refused with `database`, so a setting is never quietly ignored.
    pub fn transport(&self) -> Result<Transport, UnreadableTransport> {
        let chosen = self
            .transport
            .as_ref()
            .map(|setting| setting.value.trim().to_ascii_lowercase());
        match chosen.as_deref() {
            None | Some("database") => match self.nats_url.as_ref().or(self.nats_root.as_ref()) {
                Some(unused) => Err(UnreadableTransport::NatsUnused(unused.source.clone())),
                None => Ok(Transport::Database),
            },
            Some("nats") => {
                let Some(address) = &self.nats_url else {
                    return Err(UnreadableTransport::NoServer(
                        self.transport
                            .as_ref()
                            .map(|setting| setting.source.clone())
                            .unwrap_or_default(),
                    ));
                };

                Ok(Transport::Nats {
                    address: address.value.trim().to_owned(),
                    root: self
                        .nats_root
                        .as_ref()
                        .map_or(ROOT, |root| root.value.trim())
                        .to_owned(),
                })
            }
            Some(_) => Err(UnreadableTransport::Unknown(
                self.transport
                    .clone()
                    .expect("only a transport set is chosen"),
            )),
        }
    }
}

impl Transport {
    /// Connects to where the messages travel. On NATS it declares the stream,
    /// or brings the one there up to date, so an empty server needs nothing done by hand.
    pub async fn connected(&self) -> Result<Messages, JetStreamError> {
        match self {
            Self::Database => Ok(Messages::InTheDatabase),
            Self::Nats { address, root } => {
                let jetstream = JetStream::connect(address, root).await?;
                jetstream.declare().await?;

                Ok(Messages::OverNats(Box::new(jetstream)))
            }
        }
    }
}

impl Display for Transport {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database => write!(f, "with its messages in the database"),
            Self::Nats { root, .. } => write!(f, "with its messages on NATS, on the stream {root}"),
        }
    }
}
