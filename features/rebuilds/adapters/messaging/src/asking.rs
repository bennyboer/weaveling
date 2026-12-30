use std::sync::Arc;

use async_trait::async_trait;
use outbox::{Origin, Outbox};
use rebuilds_core::{AskingError, AskingForRebuilds};
use rebuilds_support::RebuildRequestDTO;
use transactions::Transaction;

const REQUEST: &str = "rebuild-request";

/// Hands a request to rebuild a list on through the rebuilds' own outbox, as `rebuild.requested`.
pub struct OutboxAsking {
    outbox: Arc<dyn Outbox>,
}

impl OutboxAsking {
    pub fn new(outbox: Arc<dyn Outbox>) -> Self {
        Self { outbox }
    }
}

#[async_trait]
impl AskingForRebuilds for OutboxAsking {
    async fn ask(
        &self,
        transaction: &mut Transaction,
        request: &RebuildRequestDTO,
    ) -> Result<(), AskingError> {
        self.outbox
            .enqueue_within(
                transaction,
                Origin::unversioned(&request.list, REQUEST),
                &request.message(),
            )
            .await
            .map_err(AskingError::backend)
    }
}

#[cfg(test)]
mod tests {
    use clock::FixedClock;
    use messaging::FakePublisher;
    use outbox::InMemoryOutbox;
    use rebuilds_support::StartedBy;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;

    #[tokio::test]
    async fn a_request_goes_out_once_the_transaction_commits() {
        // given: an outbox and a request of an operator
        let clock = Arc::new(FixedClock::new(clock::at(5_000)));
        let heard = Arc::new(FakePublisher::default());
        let outbox = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let request = RebuildRequestDTO {
            list: "scene-catalog".to_owned(),
            by: StartedBy::Operator {
                account: "account_1".to_owned(),
            },
            requested_at: clock::at(5_000),
        };

        // when: it is asked in a transaction that commits
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        OutboxAsking::new(outbox.clone())
            .ask(&mut transaction, &request)
            .await
            .expect("asking should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
        outbox.deliver(16).await.expect("delivering should succeed");

        // then: one request goes out, as it was asked
        let published = heard.heard();
        assert_eq!(published.len(), 1);
        assert_eq!(
            rebuilds_support::rebuild_request_in(&published[0]).expect("a request"),
            request
        );
    }
}
