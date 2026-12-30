use std::sync::Arc;

use async_trait::async_trait;
use messaging::{Listener, ListenerName, Message, NotHandled, RoutingKey, Subscription, Unshaped};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::walking::Keeping;
use crate::{Failed, Rebuild, StartedBy};

/// An operator asking for one list to be rebuilt from the start.
pub const REQUESTED: &str = "rebuild.requested";

/// How often a request tries again to start the rebuild, when the run changed meanwhile.
const TRIES: u8 = 3;

/// An operator asking for one list to be rebuilt from the start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebuildRequest {
    /// The list to rebuild.
    pub list: String,
    /// The operator who asked.
    pub account: String,
    #[serde(with = "time::serde::rfc3339")]
    pub requested_at: OffsetDateTime,
}

impl RebuildRequest {
    /// The message that asks for it.
    pub fn message(&self) -> Message {
        Message::opening(
            RoutingKey::parse(REQUESTED).expect("the routing key of a rebuild request is plain"),
            serde_json::to_value(self).expect("a rebuild request is always written"),
            self.requested_at,
        )
    }

    /// The request a message carries.
    pub fn in_message(message: &Message) -> Result<Self, Unshaped> {
        message.payload_as()
    }
}

/// Starts the rebuild of one of a feature's lists, when an operator asks for it.
///
/// A request for a list of another feature is not for it, and changes nothing.
/// A list rebuilt now, or started since it was asked, is left as it is, so a request heard twice starts one rebuild.
pub struct StartRequestedRebuilds {
    named: &'static str,
    feature: &'static str,
    lists: Vec<Arc<dyn Rebuild>>,
    keeping: Keeping,
}

impl StartRequestedRebuilds {
    pub(crate) fn of(
        named: &'static str,
        feature: &'static str,
        lists: Vec<Arc<dyn Rebuild>>,
        keeping: Keeping,
    ) -> Self {
        Self {
            named,
            feature,
            lists,
            keeping,
        }
    }

    async fn start(&self, message: &Message) -> Result<(), Failed> {
        let request = RebuildRequest::in_message(message)?;
        let Some(list) = self.lists.iter().find(|list| list.named() == request.list) else {
            return Ok(());
        };

        for _ in 0..TRIES {
            let mut held = self.keeping.held(list.as_ref(), self.feature).await?;
            let started_since = held
                .run
                .rebuild
                .started_at
                .is_some_and(|started| started >= request.requested_at);
            if held.run.is_running() || started_since {
                return Ok(());
            }
            let about = list.about().await?;
            held.run.start(
                StartedBy::Operator {
                    account: request.account.clone(),
                },
                about,
                self.keeping.clock.now(),
            );
            if self.keeping.keep(&mut held, true).await? {
                return Ok(());
            }
        }

        Err("the rebuild changed each time it was to be started".into())
    }
}

#[async_trait]
impl Listener for StartRequestedRebuilds {
    fn named(&self) -> ListenerName {
        ListenerName::parse(self.named).expect("a listener's name is written at compile time")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        vec![Subscription::parse(REQUESTED).expect("a plain pattern")]
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        self.start(message).await.map_err(|because| NotHandled {
            listener: self.named(),
            routing: message.routing.clone(),
            because,
        })
    }
}
