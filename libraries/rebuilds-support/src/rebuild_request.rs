use std::sync::Arc;

use async_trait::async_trait;
use messaging::{Listener, ListenerName, Message, NotHandled, RoutingKey, Subscription, Unshaped};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::walking::Keeping;
use crate::{Failed, Rebuild, RestatedCopy, StartedBy};

/// Somebody asking for one list to be rebuilt from the start.
pub const REQUESTED: &str = "rebuild.requested";

/// How often a request tries again to start the rebuild, when the run changed meanwhile.
const TRIES: u8 = 3;

/// A request to rebuild one list from the start: by an operator, or by a copy that waits for its owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebuildRequest {
    /// The list to rebuild.
    pub list: String,
    /// Who asked: an operator, or a copy rebuilt automatically.
    pub by: StartedBy,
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

/// Starts the rebuild of one of a feature's lists or copies, when it is asked for.
///
/// A request for a list of another feature is not for it, and changes nothing.
/// A rebuild started at or after the request already covers it, so a request heard twice starts one rebuild.
/// A rebuild that started before the request starts again, so all it does comes after the request.
/// It starts no earlier than the request, so whoever asked can tell that it is covered.
pub struct StartRequestedRebuilds {
    named: &'static str,
    feature: &'static str,
    lists: Vec<Arc<dyn Rebuild>>,
    copies: Vec<Arc<dyn RestatedCopy>>,
    keeping: Keeping,
}

impl StartRequestedRebuilds {
    pub(crate) fn of(
        named: &'static str,
        feature: &'static str,
        lists: Vec<Arc<dyn Rebuild>>,
        copies: Vec<Arc<dyn RestatedCopy>>,
        keeping: Keeping,
    ) -> Self {
        Self {
            named,
            feature,
            lists,
            copies,
            keeping,
        }
    }

    async fn start(&self, message: &Message) -> Result<(), Failed> {
        let request = RebuildRequest::in_message(message)?;
        let list = self.lists.iter().find(|list| list.named() == request.list);
        let copy = self.copies.iter().find(|copy| copy.named() == request.list);
        let (named, listeners, shape) = match (list, copy) {
            (Some(list), _) => (list.named(), list.listeners(), list.shape()),
            (None, Some(copy)) => (copy.named(), copy.listeners(), copy.shape()),
            (None, None) => return Ok(()),
        };

        for _ in 0..TRIES {
            let mut held = self
                .keeping
                .held(named, listeners, self.feature, shape)
                .await?;
            let covered = held
                .run
                .rebuild
                .started_at
                .is_some_and(|started| started >= request.requested_at);
            if covered {
                return Ok(());
            }
            let at = self.keeping.clock.now().max(request.requested_at);
            let kept = match (list, copy) {
                (Some(list), _) => {
                    let about = list.about().await?;
                    held.run.start(request.by.clone(), about, at);
                    self.keeping.keep(&mut held, true).await?
                }
                (None, Some(copy)) => {
                    self.keeping
                        .wait_for_owner(&mut held, copy.as_ref(), request.by.clone(), at)
                        .await?
                }
                (None, None) => return Ok(()),
            };
            if kept {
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
