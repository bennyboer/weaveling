use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::future::Either;
use thiserror::Error;

use crate::concurrency_limit::ConcurrencyLimit;
use crate::listening::{Delivery, Listener, ListenerName, NotHandled};
use crate::message::Message;
use crate::routing::Subscription;

/// How long a listener may take to handle a message, or messages that waited together,
/// unless it says otherwise.
pub const HANDLING_TIME_LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Error)]
#[error("the handling took longer than {limit:?}, so it was given up")]
pub struct TookTooLong {
    pub limit: Duration,
}

/// Refuses a message whose handling takes longer than the listener's time limit allows,
/// so it is offered again later, like any other message refused.
/// Messages that waited together and are handled together share one time limit.
pub struct TimeLimitedListener {
    listener: Arc<dyn Listener>,
}

impl TimeLimitedListener {
    pub fn wrapping(listener: Arc<dyn Listener>) -> Arc<dyn Listener> {
        Arc::new(Self { listener })
    }

    fn too_long(&self, message: &Message) -> NotHandled {
        tracing::warn!(
            listener = %self.listener.named(),
            routing = %message.routing,
            limit = ?self.listener.time_limit(),
            "a message took longer to handle than its time limit"
        );

        NotHandled::because(
            self.listener.named(),
            message.routing.clone(),
            TookTooLong {
                limit: self.listener.time_limit(),
            },
        )
    }
}

#[async_trait]
impl Listener for TimeLimitedListener {
    fn named(&self) -> ListenerName {
        self.listener.named()
    }

    fn listens_to(&self) -> Vec<Subscription> {
        self.listener.listens_to()
    }

    fn delivery(&self) -> Delivery {
        self.listener.delivery()
    }

    fn holds_a_connection_while_handling(&self) -> bool {
        self.listener.holds_a_connection_while_handling()
    }

    fn concurrency_limit(&self) -> Option<ConcurrencyLimit> {
        self.listener.concurrency_limit()
    }

    fn time_limit(&self) -> Duration {
        self.listener.time_limit()
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        let handling = std::pin::pin!(self.listener.handle(message));
        let waiting = std::pin::pin!(runtime::sleep(self.listener.time_limit()));
        match futures_util::future::select(handling, waiting).await {
            Either::Left((answer, _)) => answer,
            Either::Right(_) => Err(self.too_long(message)),
        }
    }

    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        let handling = std::pin::pin!(self.listener.handle_all(messages));
        let waiting = std::pin::pin!(runtime::sleep(self.listener.time_limit()));
        match futures_util::future::select(handling, waiting).await {
            Either::Left((answers, _)) => answers,
            Either::Right(_) => messages
                .iter()
                .map(|message| Err(self.too_long(message)))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::OffsetDateTime;

    use super::*;
    use crate::routing::RoutingKey;

    struct Slow {
        taking: Duration,
        limit: Duration,
    }

    #[async_trait]
    impl Listener for Slow {
        fn named(&self) -> ListenerName {
            ListenerName::parse("index-ideas").expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        fn delivery(&self) -> Delivery {
            Delivery::Fleeting
        }

        fn holds_a_connection_while_handling(&self) -> bool {
            false
        }

        fn time_limit(&self) -> Duration {
            self.limit
        }

        async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
            tokio::time::sleep(self.taking).await;
            Ok(())
        }
    }

    fn a_message() -> Message {
        Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            json!({}),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn slow_listener(taking: Duration, limit: Duration) -> Arc<dyn Listener> {
        TimeLimitedListener::wrapping(Arc::new(Slow { taking, limit }))
    }

    fn took_too_long(answer: &Result<(), NotHandled>) -> bool {
        matches!(answer, Err(refused) if refused.because.is::<TookTooLong>())
    }

    #[tokio::test]
    async fn a_message_handled_within_the_time_limit_is_handled() {
        // given: a listener handling well within its time limit
        let listener = slow_listener(Duration::from_millis(10), Duration::from_secs(5));

        // when: it handles a message
        let answer = listener.handle(&a_message()).await;

        // then: the message was handled
        assert!(answer.is_ok(), "{answer:?}");
    }

    #[tokio::test]
    async fn a_message_taking_longer_than_the_time_limit_is_refused() {
        // given: a listener taking longer than its time limit
        let listener = slow_listener(Duration::from_secs(5), Duration::from_millis(50));

        // when: it handles a message
        let answer = listener.handle(&a_message()).await;

        // then: the message was refused because it took too long
        assert!(took_too_long(&answer), "{answer:?}");
    }

    #[tokio::test]
    async fn messages_handled_together_share_one_time_limit_and_are_each_refused_past_it() {
        // given: a listener whose each handling fits the time limit, but not all three together
        let listener = slow_listener(Duration::from_millis(40), Duration::from_millis(100));

        // when: it handles three messages that waited together
        let answers = listener
            .handle_all(&[a_message(), a_message(), a_message()])
            .await;

        // then: each of them was refused because they took too long
        assert_eq!(answers.len(), 3);
        assert!(answers.iter().all(took_too_long), "{answers:?}");
    }

    struct Plain;

    #[async_trait]
    impl Listener for Plain {
        fn named(&self) -> ListenerName {
            ListenerName::parse("index-ideas").expect("a plain name is fine")
        }

        fn listens_to(&self) -> Vec<Subscription> {
            vec![Subscription::parse("#").expect("a plain pattern is fine")]
        }

        async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
            Ok(())
        }
    }

    #[test]
    fn a_listener_may_take_a_minute_to_handle_a_message_unless_it_says_otherwise() {
        // given: a listener that says nothing about its time limit
        let listener = TimeLimitedListener::wrapping(Arc::new(Plain));

        // when: its time limit is asked for
        let limit = listener.time_limit();

        // then: it is a minute
        assert_eq!(limit, Duration::from_secs(60));
    }
}
