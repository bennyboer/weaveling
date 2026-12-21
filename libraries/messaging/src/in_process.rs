use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use tokio::sync::watch;

use crate::delivering::Deliveries;
use crate::listening::{Listener, ListenerName, Publisher, StoppedAt, Undelivered};
use crate::message::Message;

pub struct InProcessDispatcher {
    listeners: RwLock<Vec<Arc<dyn Listener>>>,
    registered: watch::Sender<usize>,
    deliveries: Arc<dyn Deliveries>,
}

impl InProcessDispatcher {
    pub fn queueing_to(deliveries: Arc<dyn Deliveries>) -> Self {
        Self {
            listeners: RwLock::new(Vec::new()),
            registered: watch::channel(0).0,
            deliveries,
        }
    }

    pub fn listen(&self, listener: Arc<dyn Listener>) {
        let mut listeners = self.listeners.write().expect("messaging lock poisoned");

        assert!(
            !listeners
                .iter()
                .any(|held| held.named() == listener.named()),
            "{} is already listening: a name is a queue, so a second one under it would quietly \
             eat the first one's messages",
            listener.named()
        );

        listeners.push(listener);
        self.registered.send_modify(|count| *count += 1);
    }

    /// The names of the listeners registered, in the order they were registered.
    pub fn listener_names(&self) -> Vec<ListenerName> {
        self.listeners()
            .iter()
            .map(|listener| listener.named())
            .collect()
    }

    /// Changes each time a listener is registered, as listeners are registered in turn, the earlier ones first.
    pub(crate) fn when_registered(&self) -> watch::Receiver<usize> {
        self.registered.subscribe()
    }

    pub(crate) fn listeners(&self) -> Vec<Arc<dyn Listener>> {
        self.listeners
            .read()
            .expect("messaging lock poisoned")
            .clone()
    }

    fn interested_in(&self, message: &Message) -> Vec<Arc<dyn Listener>> {
        self.listeners
            .read()
            .expect("messaging lock poisoned")
            .iter()
            .filter(|listener| listener.hears(&message.routing))
            .cloned()
            .collect()
    }
}

/// The listeners a message is handed to, each with what it is handed:
/// a redelivery hands the message it carries to the one listener it names, and nothing to anyone else;
/// any other message is handed as it is to every listener that hears it.
impl InProcessDispatcher {
    fn addressed(&self, message: &Message) -> Result<Vec<(ListenerName, Message)>, Undelivered> {
        match message.redelivered() {
            Some(redelivered) => redelivered
                .map(|addressed| vec![addressed])
                .map_err(|why| Undelivered::because(message.routing.clone(), why)),
            None => Ok(self.handed_to_who_hears(message)),
        }
    }

    /// Each listener that hears the message, with the message as it is.
    pub(crate) fn handed_to_who_hears(&self, message: &Message) -> Vec<(ListenerName, Message)> {
        self.interested_in(message)
            .into_iter()
            .map(|listener| (listener.named(), message.clone()))
            .collect()
    }
}

#[async_trait]
impl Publisher for InProcessDispatcher {
    async fn publish(&self, message: Message) -> Result<(), Undelivered> {
        for (listener, handed) in self.addressed(&message)? {
            self.deliveries
                .enqueue(&listener, &handed)
                .await
                .map_err(|why| Undelivered::because(message.routing.clone(), why))?;
        }

        Ok(())
    }

    /// Hands over the messages before the first that cannot be addressed, as one batch,
    /// and stops at that one.
    async fn publish_all(&self, messages: Vec<Message>) -> Result<(), StoppedAt> {
        let Some(first) = messages.first() else {
            return Ok(());
        };
        let mut deliveries = Vec::new();
        let mut unaddressed = None;
        for (at, message) in messages.iter().enumerate() {
            match self.addressed(message) {
                Ok(addressed) => deliveries.extend(addressed),
                Err(why) => {
                    unaddressed = Some(StoppedAt { at, why });
                    break;
                }
            }
        }

        self.deliveries
            .enqueue_all(&deliveries)
            .await
            .map_err(|why| StoppedAt {
                at: 0,
                why: Undelivered::because(first.routing.clone(), why),
            })?;

        unaddressed.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;
    use thiserror::Error;

    use clock::FixedClock;

    use super::*;
    use crate::consuming::DeliveryConsumer;
    use crate::deliveries::InMemoryDeliveries;
    use crate::listening::{Delivery, NotHandled};
    use crate::routing::{RoutingKey, Subscription};

    #[derive(Debug, Error)]
    #[error("this listener always refuses")]
    struct Refused;

    struct Overheard {
        name: ListenerName,
        subscriptions: Vec<Subscription>,
        delivery: Delivery,
        heard: Mutex<Vec<RoutingKey>>,
        refuses: bool,
    }

    #[async_trait]
    impl Listener for Overheard {
        fn named(&self) -> ListenerName {
            self.name.clone()
        }

        fn listens_to(&self) -> Vec<Subscription> {
            self.subscriptions.clone()
        }

        fn delivery(&self) -> Delivery {
            self.delivery
        }

        async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
            self.heard
                .lock()
                .expect("heard lock poisoned")
                .push(message.routing.clone());

            if self.refuses {
                return Err(NotHandled::because(
                    self.named(),
                    message.routing.clone(),
                    Refused,
                ));
            }

            Ok(())
        }
    }

    impl Overheard {
        fn named(name: &str, to: &str, delivery: Delivery, refuses: bool) -> Arc<Self> {
            Arc::new(Self {
                name: ListenerName::parse(name).expect("a plain name is fine"),
                subscriptions: vec![Subscription::parse(to).expect("a plain pattern is fine")],
                delivery,
                heard: Mutex::new(Vec::new()),
                refuses,
            })
        }

        fn listening_to_both(first: &str, second: &str) -> Arc<Self> {
            Arc::new(Self {
                name: ListenerName::parse("both").expect("a plain name is fine"),
                subscriptions: vec![
                    Subscription::parse(first).expect("a plain pattern is fine"),
                    Subscription::parse(second).expect("a plain pattern is fine"),
                ],
                delivery: Delivery::Kept,
                heard: Mutex::new(Vec::new()),
                refuses: false,
            })
        }

        fn listening(to: &str) -> Arc<Self> {
            Self::named("listening", to, Delivery::Kept, false)
        }

        fn what_it_heard(&self) -> Vec<String> {
            self.heard
                .lock()
                .expect("heard lock poisoned")
                .iter()
                .map(ToString::to_string)
                .collect()
        }
    }

    struct Wired {
        dispatcher: Arc<InProcessDispatcher>,
        deliveries: Arc<InMemoryDeliveries>,
        clock: Arc<FixedClock>,
    }

    impl Wired {
        fn listen(&self, listener: Arc<dyn Listener>) {
            self.dispatcher.listen(listener);
        }

        async fn publish(&self, message: Message) -> Result<(), Undelivered> {
            let handed = self.dispatcher.publish(message).await;
            self.drain().await;

            handed
        }

        async fn drain(&self) {
            DeliveryConsumer::new(
                self.dispatcher.clone(),
                self.deliveries.clone(),
                self.clock.clone(),
            )
            .drain(64)
            .await;
        }

        async fn dead(&self) -> Vec<(String, String)> {
            self.deliveries
                .dead_letters()
                .await
                .expect("reading the dead letters should succeed")
                .into_iter()
                .map(|dead| (dead.listener.to_string(), dead.message.routing.to_string()))
                .collect()
        }
    }

    fn a_workbench() -> Wired {
        let deliveries = Arc::new(InMemoryDeliveries::new());
        let clock = Arc::new(FixedClock::new(clock::at(2_000)));

        Wired {
            dispatcher: Arc::new(InProcessDispatcher::queueing_to(deliveries.clone())),
            deliveries,
            clock,
        }
    }

    fn a_message(routing: &str) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a plain key is fine"),
            json!({}),
            clock::at(1_000),
        )
    }

    #[tokio::test]
    async fn a_listener_hears_what_it_subscribed_to() {
        // given: a listener subscribed to a key
        let dispatcher = a_workbench();
        let listener = Overheard::listening("idea.captured");
        dispatcher.listen(listener.clone());

        // when: a message on that key is published
        dispatcher
            .publish(a_message("idea.captured"))
            .await
            .expect("publishing should succeed");

        // then: it hears it
        assert_eq!(listener.what_it_heard(), vec!["idea.captured"]);
    }

    #[tokio::test]
    async fn a_batch_reaches_everyone_interested_in_each_of_its_messages() {
        // given: two listeners on different keys
        let dispatcher = a_workbench();
        let captured = Overheard::named("captured", "idea.captured", Delivery::Kept, false);
        let anything = Overheard::named("anything", "idea.*", Delivery::Kept, false);
        dispatcher.listen(captured.clone());
        dispatcher.listen(anything.clone());

        // when: a batch of two messages is published
        dispatcher
            .dispatcher
            .publish_all(vec![a_message("idea.captured"), a_message("idea.retitled")])
            .await
            .expect("publishing should succeed");
        dispatcher.drain().await;

        // then: each hears what it subscribed to, in order
        assert_eq!(captured.what_it_heard(), vec!["idea.captured"]);
        assert_eq!(
            anything.what_it_heard(),
            vec!["idea.captured", "idea.retitled"]
        );
    }

    #[tokio::test]
    async fn a_listener_hears_nothing_it_did_not_subscribe_to() {
        // given: a listener subscribed to a key
        let dispatcher = a_workbench();
        let listener = Overheard::listening("idea.captured");
        dispatcher.listen(listener.clone());

        // when: a message on another key is published
        dispatcher
            .publish(a_message("board.pinned"))
            .await
            .expect("publishing should succeed");

        // then: it hears nothing
        assert!(listener.what_it_heard().is_empty());
    }

    #[tokio::test]
    async fn everyone_interested_hears_the_same_message() {
        // given: listeners subscribed exactly, by wildcard and to everything
        let dispatcher = a_workbench();
        let exact = Overheard::named("exact", "idea.captured", Delivery::Kept, false);
        let wildcard = Overheard::named("wildcard", "idea.*", Delivery::Kept, false);
        let everything = Overheard::named("everything", "#", Delivery::Kept, false);
        dispatcher.listen(exact.clone());
        dispatcher.listen(wildcard.clone());
        dispatcher.listen(everything.clone());

        // when: a message they all match is published
        dispatcher
            .publish(a_message("idea.captured"))
            .await
            .expect("publishing should succeed");

        // then: each hears it
        assert_eq!(exact.what_it_heard().len(), 1);
        assert_eq!(wildcard.what_it_heard().len(), 1);
        assert_eq!(everything.what_it_heard().len(), 1);
    }

    #[tokio::test]
    #[should_panic(expected = "is already listening")]
    async fn two_listeners_may_not_share_a_name() {
        // given: a listener
        let dispatcher = a_workbench();
        dispatcher.listen(Overheard::listening("idea.captured"));

        // when: another of the same name listens
        dispatcher.listen(Overheard::listening("idea.retitled"));
    }

    #[tokio::test]
    async fn a_listener_may_bind_more_than_one_key() {
        // given: a listener bound to two keys
        let dispatcher = a_workbench();
        let listener = Overheard::listening_to_both("board.idea.pinned", "board.idea.unpinned");
        dispatcher.listen(listener.clone());

        // when: messages on both and on a third are published
        for routing in [
            "board.idea.pinned",
            "board.idea.unpinned",
            "board.idea.moved",
        ] {
            dispatcher
                .publish(a_message(routing))
                .await
                .expect("publishing should succeed");
        }

        // then: it hears those on its two keys
        assert_eq!(
            listener.what_it_heard(),
            vec!["board.idea.pinned", "board.idea.unpinned"],
            "several bindings on one queue is what a broker does, and the key between them is left \
             out"
        );
    }

    #[tokio::test]
    async fn a_message_matching_two_bindings_arrives_once() {
        // given: a listener with two bindings one key matches
        let dispatcher = a_workbench();
        let listener = Overheard::listening_to_both("board.#", "board.idea.pinned");
        dispatcher.listen(listener.clone());

        // when: a message on that key is published
        dispatcher
            .publish(a_message("board.idea.pinned"))
            .await
            .expect("publishing should succeed");

        // then: it arrives once
        assert_eq!(
            listener.what_it_heard().len(),
            1,
            "a queue bound twice still receives a message once, and so must a listener"
        );
    }

    #[tokio::test]
    async fn a_message_nobody_wants_is_not_a_failure() {
        // given: nobody listening
        let dispatcher = a_workbench();

        // expect: a message can still be published
        dispatcher
            .publish(a_message("idea.captured"))
            .await
            .expect("nobody listening is not an error, it is just quiet");
    }

    #[tokio::test]
    async fn a_listener_is_kept_unless_it_says_otherwise() {
        // given: a listener that says nothing of its delivery
        struct Quiet;

        #[async_trait]
        impl Listener for Quiet {
            fn named(&self) -> ListenerName {
                ListenerName::parse("quiet").expect("a plain name is fine")
            }

            fn listens_to(&self) -> Vec<Subscription> {
                vec![Subscription::parse("#").expect("a plain pattern is fine")]
            }

            async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
                Ok(())
            }
        }

        // then: it is kept
        assert_eq!(
            Quiet.delivery(),
            Delivery::Kept,
            "losing a message must be chosen, never inherited"
        );
    }

    #[tokio::test]
    async fn nothing_is_dead_lettered_when_every_listener_copes() {
        // given: a listener that copes
        let dispatcher = a_workbench();
        dispatcher.listen(Overheard::listening("idea.captured"));

        // when: a message for it is published
        dispatcher
            .publish(a_message("idea.captured"))
            .await
            .expect("publishing should succeed");

        // then: nothing is dead lettered
        assert!(dispatcher.dead().await.is_empty());
        // and: nothing waits
        assert_eq!(
            dispatcher
                .deliveries
                .waiting()
                .await
                .expect("counting should succeed"),
            0,
            "a delivery that was taken is done with, not left for the next drain"
        );
    }

    #[tokio::test]
    async fn a_listener_may_publish_while_being_told() {
        // given: a listener that publishes while being told
        struct Echoing {
            dispatcher: Arc<InProcessDispatcher>,
        }

        #[async_trait]
        impl Listener for Echoing {
            fn named(&self) -> ListenerName {
                ListenerName::parse("echoing").expect("a plain name is fine")
            }

            fn listens_to(&self) -> Vec<Subscription> {
                vec![Subscription::parse("idea.captured").expect("a plain pattern is fine")]
            }

            async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
                let answer = message.answering(
                    RoutingKey::parse("board.pinned").expect("a plain key is fine"),
                    json!({}),
                    clock::at(1_001),
                );
                let _ = self.dispatcher.publish(answer).await;

                Ok(())
            }
        }

        // and: one listening to what it publishes
        let dispatcher = a_workbench();
        let onward = Overheard::listening("board.pinned");
        dispatcher.listen(onward.clone());
        dispatcher.listen(Arc::new(Echoing {
            dispatcher: dispatcher.dispatcher.clone(),
        }));

        // when: a message for the first is published
        dispatcher
            .publish(a_message("idea.captured"))
            .await
            .expect("a listener publishing must not deadlock the dispatcher");
        dispatcher.drain().await;

        // then: the second hears what the first published
        assert_eq!(onward.what_it_heard(), vec!["board.pinned"]);
    }

    #[tokio::test]
    async fn what_a_listener_hears_keeps_the_conversation_it_arrived_in() {
        // given: a listener remembering the conversations it hears
        struct Remembering {
            seen: Mutex<Vec<String>>,
        }

        #[async_trait]
        impl Listener for Remembering {
            fn named(&self) -> ListenerName {
                ListenerName::parse("remembering").expect("a plain name is fine")
            }

            fn listens_to(&self) -> Vec<Subscription> {
                vec![Subscription::parse("#").expect("a plain pattern is fine")]
            }

            async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
                self.seen
                    .lock()
                    .expect("seen lock poisoned")
                    .push(message.conversation.to_string());

                Ok(())
            }
        }

        let dispatcher = a_workbench();
        let listener = Arc::new(Remembering {
            seen: Mutex::new(Vec::new()),
        });
        dispatcher.listen(listener.clone());
        // and: a message opening a conversation
        let opening = a_message("idea.captured");
        let conversation = opening.conversation.to_string();

        // when: it and an answer to it are published
        dispatcher
            .publish(opening.clone())
            .await
            .expect("publishing should succeed");
        dispatcher
            .publish(opening.answering(
                RoutingKey::parse("board.pinned").expect("a plain key is fine"),
                json!({}),
                clock::at(1_001),
            ))
            .await
            .expect("publishing should succeed");

        // then: the listener heard both in that conversation
        assert_eq!(
            listener.seen.lock().expect("seen lock poisoned").as_slice(),
            [conversation.clone(), conversation],
            "both hops must be traceable to the same request"
        );
    }
}
