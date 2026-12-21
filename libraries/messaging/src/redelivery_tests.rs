use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;

use crate::deliveries::InMemoryDeliveries;
use crate::delivering::Deliveries;
use crate::in_process::InProcessDispatcher;
use crate::listening::{Listener, ListenerName, NotHandled, Publisher};
use crate::message::Message;
use crate::redelivery::Unredeliverable;
use crate::routing::{RoutingKey, Subscription};

struct Hearing {
    name: &'static str,
    to: &'static str,
}

#[async_trait]
impl Listener for Hearing {
    fn named(&self) -> ListenerName {
        ListenerName::parse(self.name).expect("a plain name is fine")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        vec![Subscription::parse(self.to).expect("a plain pattern is fine")]
    }

    async fn handle(&self, _message: &Message) -> Result<(), NotHandled> {
        Ok(())
    }
}

fn a_listener(named: &str) -> ListenerName {
    ListenerName::parse(named).expect("a plain name is fine")
}

fn refused() -> Message {
    let opening = Message::opening(
        RoutingKey::parse("idea.captured").expect("a plain key is fine"),
        json!({ "title": "The loom" }),
        clock::at(1_000),
    );

    opening.answering(
        RoutingKey::parse("idea.retitled").expect("a plain key is fine"),
        json!({ "title": "The great loom" }),
        clock::at(1_010),
    )
}

fn a_message(routing: &str) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a plain key is fine"),
        json!({}),
        clock::at(1_020),
    )
}

#[test]
fn a_redelivery_carries_the_message_refused_whole() {
    // given: a message refused
    let refused = refused();

    // when: it is to be redelivered to its listener
    let redelivery =
        Message::redelivering(&a_listener("catalogue-idea"), &refused, clock::at(2_000));

    // then: the redelivery names the listener and carries the message as it was
    let (listener, carried) = redelivery
        .redelivered()
        .expect("it is a redelivery")
        .expect("it carries a message");
    assert_eq!(listener, a_listener("catalogue-idea"));
    assert_eq!(
        carried, refused,
        "the listener handles the very message it refused, so its inbox knows it again"
    );
}

#[test]
fn a_redelivery_answers_the_message_refused_on_its_listeners_key() {
    // given: a message refused
    let refused = refused();

    // when: it is to be redelivered
    let redelivery =
        Message::redelivering(&a_listener("catalogue-idea"), &refused, clock::at(2_000));

    // then: it is a message of its own, on the listener's key, in the same conversation
    assert_eq!(redelivery.routing.to_string(), "redeliver.catalogue-idea");
    assert_ne!(redelivery.id, refused.id);
    assert_eq!(redelivery.caused_by, Some(refused.id));
    assert_eq!(redelivery.conversation, refused.conversation);
    assert_eq!(redelivery.occurred_at, clock::at(2_000));
}

#[test]
fn a_message_on_any_other_key_is_no_redelivery() {
    // expect: messages on other keys are no redelivery
    for routing in [
        "idea.captured",
        "redeliver",
        "redeliver.catalogue-idea.again",
    ] {
        assert!(a_message(routing).redelivered().is_none(), "{routing}");
    }
}

#[test]
fn a_redelivery_naming_no_listener_or_carrying_no_message_is_unredeliverable() {
    // given: a redelivery naming no listener's name, and one carrying something else
    let unnamed = Message::opening(
        RoutingKey::parse("redeliver.Catalogue_Idea").expect("a plain key is fine"),
        json!({}),
        clock::at(1_000),
    );
    let uncarried = Message::opening(
        RoutingKey::parse("redeliver.catalogue-idea").expect("a plain key is fine"),
        json!({ "nothing": "much" }),
        clock::at(1_000),
    );

    // expect: neither can be redelivered
    assert!(matches!(
        unnamed.redelivered(),
        Some(Err(Unredeliverable::Unnamed(_)))
    ));
    assert!(matches!(
        uncarried.redelivered(),
        Some(Err(Unredeliverable::Uncarried(_)))
    ));
}

struct Wired {
    dispatcher: InProcessDispatcher,
    deliveries: Arc<InMemoryDeliveries>,
}

impl Wired {
    fn hearing_ideas_and_everything() -> Self {
        let deliveries = Arc::new(InMemoryDeliveries::new());
        let dispatcher = InProcessDispatcher::queueing_to(deliveries.clone());
        dispatcher.listen(Arc::new(Hearing {
            name: "catalogue-idea",
            to: "idea.#",
        }));
        dispatcher.listen(Arc::new(Hearing {
            name: "board-idea",
            to: "idea.#",
        }));
        dispatcher.listen(Arc::new(Hearing {
            name: "hear-everything",
            to: "#",
        }));

        Self {
            dispatcher,
            deliveries,
        }
    }

    async fn handed(&self, listener: &str) -> Vec<Message> {
        self.deliveries
            .claim_due(&a_listener(listener), clock::at(3_000), 16)
            .await
            .expect("claiming should succeed")
            .into_iter()
            .map(|queued| queued.message)
            .collect()
    }
}

#[tokio::test]
async fn a_redelivery_hands_the_message_it_carries_only_to_the_listener_it_names() {
    // given: two listeners hearing ideas and one hearing everything
    let wired = Wired::hearing_ideas_and_everything();
    let refused = refused();

    // when: a message is redelivered to one of them
    wired
        .dispatcher
        .publish(Message::redelivering(
            &a_listener("catalogue-idea"),
            &refused,
            clock::at(2_000),
        ))
        .await
        .expect("publishing should succeed");

    // then: that one is handed the message it refused
    assert_eq!(wired.handed("catalogue-idea").await, vec![refused]);
    // and: nobody else is handed anything, not even who hears everything
    assert!(
        wired.handed("board-idea").await.is_empty(),
        "a listener that handled the message once would handle it twice"
    );
    assert!(wired.handed("hear-everything").await.is_empty());
}

#[tokio::test]
async fn a_batch_hands_a_redelivery_to_its_listener_and_the_rest_to_whoever_hears_them() {
    // given: two listeners hearing ideas and one hearing everything
    let wired = Wired::hearing_ideas_and_everything();
    let refused = refused();
    let dropped = a_message("idea.dropped");

    // when: a batch with a redelivery and another message is published
    wired
        .dispatcher
        .publish_all(vec![
            Message::redelivering(&a_listener("catalogue-idea"), &refused, clock::at(2_000)),
            dropped.clone(),
        ])
        .await
        .expect("publishing should succeed");

    // then: the redelivery's listener is handed both, the others only the other message
    assert_eq!(
        wired.handed("catalogue-idea").await,
        vec![refused, dropped.clone()]
    );
    assert_eq!(wired.handed("board-idea").await, vec![dropped.clone()]);
    assert_eq!(wired.handed("hear-everything").await, vec![dropped]);
}

#[tokio::test]
async fn a_batch_stops_at_a_redelivery_carrying_no_message_and_hands_over_what_came_before() {
    // given: two listeners hearing ideas and one hearing everything
    let wired = Wired::hearing_ideas_and_everything();
    let captured = a_message("idea.captured");
    let uncarried = a_message("redeliver.catalogue-idea");

    // when: a batch with a redelivery carrying no message is published
    let stopped = wired
        .dispatcher
        .publish_all(vec![captured.clone(), uncarried, a_message("idea.dropped")])
        .await
        .expect_err("a redelivery carrying nothing cannot be handed over");

    // then: it stops there
    assert_eq!(stopped.at, 1);
    // and: what came before is handed over, what came after is not
    assert_eq!(wired.handed("board-idea").await, vec![captured]);
}
