use async_trait::async_trait;
use messaging::{Failure, GIVEN_UP, Handler, Message, WithoutInbox};
use refusals_core::{GivenUp, RefusalId, RefusalsCore};

/// Keeps each listener giving up on a message as a refusal, under the id of the message telling it.
/// Hearing that message twice keeps the refusal once, so it needs no inbox.
pub struct KeepRefusalsListener {
    refusals: RefusalsCore,
}

impl KeepRefusalsListener {
    pub fn new(refusals: RefusalsCore) -> Self {
        Self { refusals }
    }
}

#[async_trait]
impl Handler for KeepRefusalsListener {
    const NAME: &'static str = "keep-refusals";
    const LISTENS_TO: &'static [&'static str] = &[GIVEN_UP];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let gave_up = message.given_up()?;
        self.refusals
            .keep(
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
    use messaging::{FakePublisher, ListenerName, RoutingKey};
    use outbox::InMemoryOutbox;
    use refusals_catalog::InMemoryRefusalCatalog;
    use refusals_core::{RefusalCatalog, RefusalFilter, RefusalsStores};
    use serde_json::json;
    use transacting::InMemoryTransactions;

    use super::*;
    use crate::OutboxRedelivering;

    fn kept_in(catalog: Arc<dyn RefusalCatalog>) -> KeepRefusalsListener {
        let clock = Arc::new(FixedClock::new(clock::at(2_000)));
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts();
        let outbox = Arc::new(InMemoryOutbox::new(
            Arc::new(FakePublisher::default()),
            clock.clone(),
        ));

        KeepRefusalsListener::new(RefusalsCore::new(
            RefusalsStores {
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog,
            },
            Arc::new(OutboxRedelivering::new(outbox)),
            access.clone(),
            Arc::new(access),
            clock,
        ))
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
        let keeping = kept_in(catalog.clone());
        // and: a message telling that a listener gave up
        let (refused, telling) = telling();

        // when: it is heard twice
        for _ in 0..2 {
            keeping
                .take_in(&telling)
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
        let keeping = kept_in(Arc::new(InMemoryRefusalCatalog::new()));

        // when: it is handed the message refused rather than the one telling it was
        let (refused, _) = telling();
        let taken = keeping.take_in(&refused).await;

        // then: it refuses it
        assert!(taken.is_err());
    }
}
