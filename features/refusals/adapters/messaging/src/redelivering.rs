use std::sync::Arc;

use async_trait::async_trait;
use messaging::Message;
use outbox::{Origin, Outbox};
use refusals_core::{Redelivering, RedeliveringError, Refusal};
use time::OffsetDateTime;
use transactions::Transaction;

const REFUSAL: &str = "refusal";

/// Hands a refused message back through the refusals' own outbox, on `redeliver.<listener>`,
/// so it goes out only once the refusal is forgotten, and only to the listener that refused it.
pub struct OutboxRedelivering {
    outbox: Arc<dyn Outbox>,
}

impl OutboxRedelivering {
    pub fn new(outbox: Arc<dyn Outbox>) -> Self {
        Self { outbox }
    }
}

#[async_trait]
impl Redelivering for OutboxRedelivering {
    async fn redeliver(
        &self,
        transaction: &mut Transaction,
        refusal: &Refusal,
        now: OffsetDateTime,
    ) -> Result<(), RedeliveringError> {
        self.outbox
            .enqueue_within(
                transaction,
                Origin::unversioned(&refusal.id.to_string(), REFUSAL),
                &Message::redelivering(&refusal.listener, &refusal.message, now),
            )
            .await
            .map_err(RedeliveringError::backend)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use clock::FixedClock;
    use messaging::{FakePublisher, ListenerName, RoutingKey};
    use outbox::InMemoryOutbox;
    use refusals_core::RefusalId;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;

    #[tokio::test]
    async fn a_refusal_goes_back_to_its_own_listener_once_the_transaction_commits() {
        // given: an outbox and a refusal of one listener
        let clock = Arc::new(FixedClock::new(clock::at(5_000)));
        let heard = Arc::new(FakePublisher::default());
        let outbox = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let redelivering = OutboxRedelivering::new(outbox.clone());
        let refused = Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            serde_json::json!({ "nothing": "much" }),
            clock::at(1_000),
        );
        let refusal = Refusal {
            id: RefusalId::generate(clock::at(1_001)),
            listener: ListenerName::parse("catalogue-idea").expect("a plain name is fine"),
            message: refused.clone(),
            attempts: 5,
            why: "it refused five times".to_owned(),
            given_up_at: clock::at(1_001),
            acknowledged_at: None,
        };

        // when: it is redelivered in a transaction that commits
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        redelivering
            .redeliver(&mut transaction, &refusal, clock::at(5_000))
            .await
            .expect("redelivering should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
        outbox.deliver(16).await.expect("delivering should succeed");

        // then: one message goes out, for that listener only, carrying the message refused
        let published = heard.heard();
        assert_eq!(published.len(), 1);
        let (listener, carried) = published[0]
            .redelivered()
            .expect("it is a redelivery")
            .expect("it can be read");
        assert_eq!(listener, refusal.listener);
        assert_eq!(carried, refused);
    }
}
