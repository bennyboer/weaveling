use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::listening::{Delivery, Listener, ListenerName, NotHandled};
use crate::message::Message;
use crate::routing::{RoutingKey, Subscription};

/// The percentage of a feature's pool its listeners may use unless told otherwise.
/// The rest stays free for requests and whatever else reads or writes.
pub const LISTENERS_SHARE_OF_POOL: u8 = 50;

/// How many messages a feature's listeners handle at once at most, shared by all of them.
/// A feature's listeners share its pool of connections with requests and everything else.
/// Holding them to a share of it leaves the rest free, so a burst of messages never takes
/// every connection a request is waiting for.
#[derive(Clone)]
pub struct ConcurrencyLimit(Arc<Semaphore>);

impl ConcurrencyLimit {
    pub fn of(how_many: usize) -> Self {
        Self(Arc::new(Semaphore::new(how_many.max(1))))
    }

    /// A limit of the given share of a pool, in percent, rounded down but at least one.
    pub fn share_of(pooled: u32, percent: u8) -> Self {
        Self::of(pooled as usize * usize::from(percent) / 100)
    }

    /// The listener, its messages handled only while the limit leaves room for them.
    /// A listener that holds no connection while it handles a message is left as it is,
    /// so it neither waits for the feature's connections nor keeps them from others.
    pub fn applied_to(&self, listener: Arc<dyn Listener>) -> Arc<dyn Listener> {
        if !listener.holds_a_connection_while_handling() {
            return listener;
        }

        Arc::new(ConcurrencyLimitedListener {
            listener,
            limit: self.clone(),
        })
    }

    /// Waits until the limit leaves room, and keeps that room until what it gives is dropped.
    pub async fn room(&self) -> OwnedSemaphorePermit {
        self.0
            .clone()
            .acquire_owned()
            .await
            .expect("the limit is never closed")
    }
}

struct ConcurrencyLimitedListener {
    listener: Arc<dyn Listener>,
    limit: ConcurrencyLimit,
}

#[async_trait]
impl Listener for ConcurrencyLimitedListener {
    fn named(&self) -> ListenerName {
        self.listener.named()
    }

    fn listens_to(&self) -> Vec<Subscription> {
        self.listener.listens_to()
    }

    fn hears(&self, routing: &RoutingKey) -> bool {
        self.listener.hears(routing)
    }

    fn delivery(&self) -> Delivery {
        self.listener.delivery()
    }

    fn holds_a_connection_while_handling(&self) -> bool {
        true
    }

    fn concurrency_limit(&self) -> Option<ConcurrencyLimit> {
        Some(self.limit.clone())
    }

    fn time_limit(&self) -> Duration {
        self.listener.time_limit()
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        self.listener.handle(message).await
    }

    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        self.listener.handle_all(messages).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;

    struct Counted {
        name: &'static str,
        holding: bool,
        heard: AtomicUsize,
        heard_together: AtomicUsize,
    }

    impl Counted {
        fn holding_a_connection(name: &'static str) -> Arc<Self> {
            Arc::new(Self {
                name,
                holding: true,
                heard: AtomicUsize::new(0),
                heard_together: AtomicUsize::new(0),
            })
        }

        fn holding_none(name: &'static str) -> Arc<Self> {
            Arc::new(Self {
                name,
                holding: false,
                heard: AtomicUsize::new(0),
                heard_together: AtomicUsize::new(0),
            })
        }
    }

    #[async_trait]
    impl Listener for Counted {
        fn named(&self) -> ListenerName {
            ListenerName::parse(self.name).expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("everything is a subscription")]
        }

        fn delivery(&self) -> Delivery {
            Delivery::Fleeting
        }

        fn holds_a_connection_while_handling(&self) -> bool {
            self.holding
        }

        fn time_limit(&self) -> Duration {
            OWN_TIME_LIMIT
        }

        async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
            self.heard.fetch_add(1, Ordering::SeqCst);

            Ok(())
        }

        async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
            self.heard_together
                .fetch_add(messages.len(), Ordering::SeqCst);

            messages.iter().map(|_| Ok(())).collect()
        }
    }

    const OWN_TIME_LIMIT: Duration = Duration::from_secs(5);

    fn a_message() -> Message {
        Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            json!({}),
            clock::at(1_000),
        )
    }

    #[test]
    fn a_share_of_the_pool_is_rounded_down_but_never_none() {
        // expect: each share leaves the listeners as many at once as it says
        for (pooled, percent, at_once) in [
            (5, 50, 2),
            (10, 50, 5),
            (10, 30, 3),
            (5, 100, 5),
            (5, 10, 1),
            (1, 50, 1),
        ] {
            assert_eq!(
                ConcurrencyLimit::share_of(pooled, percent)
                    .0
                    .available_permits(),
                at_once,
                "{percent}% of {pooled}"
            );
        }
    }

    #[tokio::test]
    async fn room_is_kept_until_it_is_let_go() {
        // given: a limit of one
        let limit = ConcurrencyLimit::of(1);

        // when: its room is taken
        let room = limit.room().await;

        // then: none is left until it is let go
        assert_eq!(limit.0.available_permits(), 0);
        drop(room);
        assert_eq!(limit.0.available_permits(), 1);
    }

    #[tokio::test]
    async fn a_limited_listener_is_named_hears_and_handles_as_it_did_under_its_limit() {
        // given: a listener holding a connection, under a feature's limit
        let limit = ConcurrencyLimit::of(1);
        let counted = Counted::holding_a_connection("catalogue-idea");
        let listener = limit.applied_to(counted.clone());

        // when: it is handed a message
        listener
            .handle(&a_message())
            .await
            .expect("handling should succeed");

        // then: it is named, hears and handles as before
        assert_eq!(listener.named().as_str(), "catalogue-idea");
        assert!(listener.hears(&RoutingKey::parse("idea.captured").expect("a plain key")));
        assert_eq!(listener.delivery(), Delivery::Fleeting);
        assert_eq!(counted.heard.load(Ordering::SeqCst), 1);
        // and: it names the feature's limit, for the consumer to wait on
        assert!(listener.holds_a_connection_while_handling());
        let named = listener
            .concurrency_limit()
            .expect("a limited listener names its limit");
        assert!(Arc::ptr_eq(&named.0, &limit.0), "the feature's one limit");
        // and: it keeps its own time limit
        assert_eq!(listener.time_limit(), OWN_TIME_LIMIT);
    }

    #[tokio::test]
    async fn messages_that_waited_together_reach_a_limited_listener_together() {
        // given: a listener taking in messages together, under a feature's limit
        let limit = ConcurrencyLimit::of(1);
        let counted = Counted::holding_a_connection("catalogue-idea");
        let listener = limit.applied_to(counted.clone());

        // when: it is handed three messages that waited together
        let answers = listener
            .handle_all(&[a_message(), a_message(), a_message()])
            .await;

        // then: it took them in together, not one by one
        assert_eq!(answers.len(), 3);
        assert_eq!(counted.heard_together.load(Ordering::SeqCst), 3);
        assert_eq!(counted.heard.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_listener_holding_no_connection_is_left_unlimited() {
        // given: a listener that holds no connection while it handles a message
        let limit = ConcurrencyLimit::of(1);

        // when: the feature's limit is applied to it
        let listener = limit.applied_to(Counted::holding_none("broadcast-ideas"));

        // then: it is left as it is
        assert!(
            listener.concurrency_limit().is_none(),
            "a broadcast or a mail would only keep the feature's connections from those needing them"
        );
    }
}
