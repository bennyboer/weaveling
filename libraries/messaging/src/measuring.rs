use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use metrics::{Counter, Histogram};
use runtime::Instant;

use crate::concurrency_limit::ConcurrencyLimit;
use crate::listening::{Delivery, Listener, ListenerName, NotHandled};
use crate::message::Message;
use crate::routing::Subscription;

pub const MESSAGES_HANDLED: &str = "weaveling_messages_handled_total";
pub const MESSAGES_REFUSED: &str = "weaveling_messages_refused_total";
pub const MESSAGES_GIVEN_UP: &str = "weaveling_messages_given_up_total";
pub const MESSAGE_HANDLING_SECONDS: &str = "weaveling_message_handling_seconds";

/// Counts what a listener handled and refused, and how long each handling took.
/// Messages that waited together and are handled together count as one handling.
/// What is given up on is counted where it is given up, but starts at 0 here,
/// so the first message given up already shows as an increase.
pub struct CountedListener {
    listener: Arc<dyn Listener>,
    handled: Counter,
    refused: Counter,
    handling: Histogram,
}

impl CountedListener {
    pub fn wrapping(listener: Arc<dyn Listener>) -> Arc<dyn Listener> {
        let named = listener.named().to_string();
        metrics::counter!(MESSAGES_GIVEN_UP, "listener" => named.clone()).increment(0);
        Arc::new(Self {
            handled: metrics::counter!(MESSAGES_HANDLED, "listener" => named.clone()),
            refused: metrics::counter!(MESSAGES_REFUSED, "listener" => named.clone()),
            handling: metrics::histogram!(MESSAGE_HANDLING_SECONDS, "listener" => named),
            listener,
        })
    }

    fn counted(&self, answer: &Result<(), NotHandled>) {
        match answer {
            Ok(()) => self.handled.increment(1),
            Err(_) => self.refused.increment(1),
        }
    }
}

/// Counts a message a listener refused until the attempts ran out.
pub fn count_giving_up(listener: &ListenerName) {
    metrics::counter!(MESSAGES_GIVEN_UP, "listener" => listener.to_string()).increment(1);
}

#[async_trait]
impl Listener for CountedListener {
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
        let started = Instant::now();
        let answer = self.listener.handle(message).await;
        self.handling.record(started.elapsed());
        self.counted(&answer);

        answer
    }

    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        let started = Instant::now();
        let answers = self.listener.handle_all(messages).await;
        self.handling.record(started.elapsed());
        for answer in &answers {
            self.counted(answer);
        }

        answers
    }
}

#[cfg(test)]
mod tests {
    use metrics_exporter_prometheus::PrometheusBuilder;
    use serde_json::json;
    use thiserror::Error;
    use time::OffsetDateTime;

    use super::*;
    use crate::routing::RoutingKey;

    struct Picky;

    #[derive(Debug, Error)]
    #[error("not this one")]
    struct NotThisOne;

    #[async_trait]
    impl Listener for Picky {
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

        async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
            match message.routing.to_string().as_str() {
                "idea.captured" => Ok(()),
                _ => Err(NotHandled::because(
                    self.named(),
                    message.routing.clone(),
                    NotThisOne,
                )),
            }
        }
    }

    fn a_message(routing: &str) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a plain key is fine"),
            json!({}),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn what_a_listener_handled_and_refused_is_counted_by_its_name() {
        // given: a recorder that counts, and a counted listener
        let recorder = PrometheusBuilder::new().build_recorder();
        let counted = recorder.handle();
        let _counting = metrics::set_default_local_recorder(&recorder);
        let listener = CountedListener::wrapping(Arc::new(Picky));

        // when: it handles two messages and refuses one, one at a time
        for routing in ["idea.captured", "idea.dropped", "idea.captured"] {
            let _ = listener.handle(&a_message(routing)).await;
        }

        // then: each was counted, and each handling was timed
        let rendered = counted.render();
        for line in [
            "weaveling_messages_handled_total{listener=\"index-ideas\"} 2",
            "weaveling_messages_refused_total{listener=\"index-ideas\"} 1",
            "weaveling_messages_given_up_total{listener=\"index-ideas\"} 0",
            "weaveling_message_handling_seconds_count{listener=\"index-ideas\"} 3",
        ] {
            assert!(rendered.contains(line), "{line} is missing from {rendered}");
        }
    }

    #[tokio::test]
    async fn messages_handled_together_are_counted_each_but_timed_once() {
        // given: a recorder that counts, and a counted listener
        let recorder = PrometheusBuilder::new().build_recorder();
        let counted = recorder.handle();
        let _counting = metrics::set_default_local_recorder(&recorder);
        let listener = CountedListener::wrapping(Arc::new(Picky));

        // when: it handles three messages that waited together
        let answers = listener
            .handle_all(&[
                a_message("idea.captured"),
                a_message("idea.dropped"),
                a_message("idea.captured"),
            ])
            .await;

        // then: it answered for each, counted each, and timed the batch once
        assert_eq!(answers.len(), 3);
        let rendered = counted.render();
        for line in [
            "weaveling_messages_handled_total{listener=\"index-ideas\"} 2",
            "weaveling_messages_refused_total{listener=\"index-ideas\"} 1",
            "weaveling_message_handling_seconds_count{listener=\"index-ideas\"} 1",
        ] {
            assert!(rendered.contains(line), "{line} is missing from {rendered}");
        }
    }

    #[test]
    fn a_counted_listener_says_what_the_listener_says() {
        // given: a counted listener
        let listener = CountedListener::wrapping(Arc::new(Picky));

        // then: it is named, listens and is delivered as the listener it counts
        assert_eq!(listener.named().as_str(), "index-ideas");
        assert_eq!(listener.listens_to(), Picky.listens_to());
        assert_eq!(listener.delivery(), Delivery::Fleeting);
        assert!(!listener.holds_a_connection_while_handling());
        assert!(listener.concurrency_limit().is_none());
    }
}
