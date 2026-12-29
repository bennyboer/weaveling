use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, GIVEN_UP, Message};
use refusals_core::{GivenUp, RefusalId, RefusalsCore};
use transactions::Transaction;

/// Keeps each listener giving up on a message as a refusal, under the id of the message telling it.
/// It hears through the inbox.
/// A refusal tried again is gone, so a copy of the message heard after that would bring it back.
pub struct KeepRefusalsListener {
    refusals: RefusalsCore,
}

impl KeepRefusalsListener {
    pub fn new(refusals: RefusalsCore) -> Self {
        Self { refusals }
    }
}

#[async_trait]
impl KeptHandler for KeepRefusalsListener {
    const NAME: &'static str = "keep-refusals";
    const LISTENS_TO: &'static [&'static str] = &[GIVEN_UP];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let gave_up = message.given_up()?;
        self.refusals
            .keep(
                Some(transaction),
                RefusalId::from(message.id.as_uuid()),
                &GivenUp {
                    listener: gave_up.listener,
                    message: gave_up.refused,
                    attempts: gave_up.attempts,
                    why: gave_up.why,
                    at: gave_up.at,
                },
            )
            .await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{AccessAuthorizer, InMemoryAccess};
    use clock::FixedClock;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, ListenerName, RoutingKey};
    use outbox::InMemoryOutbox;
    use refusals_catalog::InMemoryRefusalCatalog;
    use refusals_core::{RefusalCatalog, RefusalFilter, RefusalsStores};
    use serde_json::json;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::OutboxRedelivering;

    fn kept_in(
        catalog: Arc<dyn RefusalCatalog>,
        transactions: Arc<InMemoryTransactions>,
    ) -> Inboxed<KeepRefusalsListener> {
        let clock = Arc::new(FixedClock::new(clock::at(2_000)));
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts();
        let outbox = Arc::new(InMemoryOutbox::new(
            Arc::new(FakePublisher::default()),
            clock.clone(),
        ));

        let keeping = KeepRefusalsListener::new(RefusalsCore::new(
            RefusalsStores {
                transactions: transactions.clone(),
                catalog,
            },
            Arc::new(OutboxRedelivering::new(outbox)),
            access.clone(),
            Arc::new(access),
            clock.clone(),
        ));

        Inboxed::new(keeping, transactions, Arc::new(InMemoryInbox::new(clock)))
    }

    fn telling() -> (Message, Message) {
        let refused = Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            json!({ "title": "a lighthouse" }),
            clock::at(1_000),
        );
        let telling = Message::giving_up(
            &ListenerName::parse("catalogue-idea").expect("a plain name is fine"),
            &refused,
            5,
            "the catalog is gone",
            clock::at(1_100),
        );

        (refused, telling)
    }

    #[tokio::test]
    async fn a_listener_giving_up_is_kept_once_under_the_id_of_the_message_telling_it() {
        // given: the listener keeping refusals
        let catalog: Arc<dyn RefusalCatalog> = Arc::new(InMemoryRefusalCatalog::new());
        let keeping = kept_in(catalog.clone(), Arc::new(InMemoryTransactions::new()));
        // and: a message telling that a listener gave up
        let (refused, telling) = telling();

        // when: it is heard twice
        for _ in 0..2 {
            keeping
                .handle(&telling)
                .await
                .expect("keeping a refusal should succeed");
        }

        // then: one refusal is kept, under that message's id, with all it told
        let found = catalog
            .found(&RefusalFilter::default(), clock::at(2_000), 10)
            .await
            .expect("finding the refusals should succeed");
        assert_eq!(found.refusals.len(), 1);
        let kept = &found.refusals[0];
        assert_eq!(kept.id, RefusalId::from(telling.id.as_uuid()));
        assert_eq!(kept.listener.as_str(), "catalogue-idea");
        assert_eq!(kept.message, refused);
        assert_eq!(kept.attempts, 5);
        assert_eq!(kept.why, "the catalog is gone");
        assert_eq!(kept.given_up_at, clock::at(1_100));
    }

    #[tokio::test]
    async fn a_message_telling_something_else_is_refused() {
        // given: the listener keeping refusals
        let keeping = kept_in(
            Arc::new(InMemoryRefusalCatalog::new()),
            Arc::new(InMemoryTransactions::new()),
        );

        // when: it is handed the message refused rather than the one telling it was
        let (refused, _) = telling();
        let taken = keeping.handle(&refused).await;

        // then: it refuses it
        assert!(taken.is_err());
    }

    #[tokio::test]
    async fn a_refusal_tried_again_does_not_come_back_when_the_message_telling_it_is_heard_late() {
        // given: a refusal kept from a message telling that a listener gave up
        let catalog: Arc<dyn RefusalCatalog> = Arc::new(InMemoryRefusalCatalog::new());
        let transactions = Arc::new(InMemoryTransactions::new());
        let keeping = kept_in(catalog.clone(), transactions.clone());
        let (_, telling) = telling();
        keeping
            .handle(&telling)
            .await
            .expect("keeping a refusal should succeed");
        // and: the refusal taken back to be tried again
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        catalog
            .take_back(&mut transaction, RefusalId::from(telling.id.as_uuid()))
            .await
            .expect("taking back should succeed")
            .expect("the refusal is kept");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: the message telling it is heard again
        keeping
            .handle(&telling)
            .await
            .expect("hearing it again is no failure");

        // then: no refusal is kept
        let found = catalog
            .found(&RefusalFilter::default(), clock::at(2_000), 10)
            .await
            .expect("finding the refusals should succeed");
        assert!(
            found.refusals.is_empty(),
            "a refusal tried again must not come back from a late copy"
        );
    }
}
