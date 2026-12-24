use std::fmt::{self, Display, Formatter};

use jetstream::{JetStream, JetStreamError, MAX_BYTES, ROOT};
use thiserror::Error;

use super::{Setting, Settings, UnfitSize};
use crate::Messages;

pub const WEAVELING_TRANSPORT: &str = "WEAVELING_TRANSPORT";
pub const WEAVELING_NATS_URL: &str = "WEAVELING_NATS_URL";
pub const WEAVELING_NATS_ROOT: &str = "WEAVELING_NATS_ROOT";
pub const WEAVELING_NATS_MAX_BYTES: &str = "WEAVELING_NATS_MAX_BYTES";

/// How the features' messages travel between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// In the same place the work is kept: in memory, in SQLite or in PostgreSQL.
    Database,
    /// Through NATS JetStream, on a stream named after the root, holding `max_bytes` at most.
    Nats {
        address: String,
        root: String,
        max_bytes: u64,
    },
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
    #[error("{setting}; {why}")]
    UnfitStreamSize { setting: Setting, why: UnfitSize },
}

impl Settings {
    /// How the features' messages travel: in the database unless told otherwise.
    /// The NATS server, root and size of the stream are only read with the transport `nats`,
    /// and refused with `database`, so a setting is never quietly ignored.
    pub fn transport(&self) -> Result<Transport, UnreadableTransport> {
        let chosen = self
            .transport
            .as_ref()
            .map(|setting| setting.value.trim().to_ascii_lowercase());
        match chosen.as_deref() {
            None | Some("database") => match self
                .nats_url
                .as_ref()
                .or(self.nats_root.as_ref())
                .or(self.nats_max_bytes.as_ref())
            {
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
                    max_bytes: match &self.nats_max_bytes {
                        None => MAX_BYTES,
                        Some(size) => match units::bytes(&size.value) {
                            Ok(0) => Err(UnfitSize::Nought),
                            Ok(bytes) => Ok(bytes),
                            Err(unreadable) => Err(UnfitSize::from(unreadable)),
                        }
                        .map_err(|why| {
                            UnreadableTransport::UnfitStreamSize {
                                setting: size.clone(),
                                why,
                            }
                        })?,
                    },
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
            Self::Nats {
                address,
                root,
                max_bytes,
            } => {
                let jetstream = JetStream::connect(address, root)
                    .await?
                    .limited_to(*max_bytes);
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
