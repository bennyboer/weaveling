use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use rebuilds_core::RebuildsCore;
use rebuilds_support::CHANGED;
use transactions::Transaction;

/// Keeps how each list's rebuild stands, as the feature keeping the list tells it.
/// A change heard late changes nothing, as each one counts up.
pub struct KeepListRebuildsListener {
    rebuilds: RebuildsCore,
}

impl KeepListRebuildsListener {
    pub fn new(rebuilds: RebuildsCore) -> Self {
        Self { rebuilds }
    }
}

#[async_trait]
impl KeptHandler for KeepListRebuildsListener {
    const NAME: &'static str = "keep-list-rebuilds";
    const LISTENS_TO: &'static [&'static str] = &[CHANGED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let rebuild = rebuilds_support::list_rebuild_in(message)?;
        self.rebuilds.keep(Some(transaction), &rebuild).await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{AccessAuthorizer, InMemoryAccess};
    use clock::FixedClock;
    use eventsourcing::Agent;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use outbox::InMemoryOutbox;
    use rebuilds_catalog::InMemoryRebuildCatalog;
    use rebuilds_core::RebuildsStores;
    use rebuilds_support::{ListRebuildDTO, Standing, StartedBy};
    use serde_json::json;
    use transactions::InMemoryTransactions;

    use super::*;

    fn kept() -> (Inboxed<KeepListRebuildsListener>, RebuildsCore) {
        let clock = Arc::new(FixedClock::new(clock::at(2_000)));
        let transactions = Arc::new(InMemoryTransactions::new());
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts();
        let rebuilds = RebuildsCore::new(
            RebuildsStores {
                transactions: transactions.clone(),
                catalog: Arc::new(InMemoryRebuildCatalog::new()),
                asking: Arc::new(crate::OutboxAsking::new(Arc::new(InMemoryOutbox::new(
                    Arc::new(FakePublisher::default()),
                    clock.clone(),
                )))),
            },
            access.clone(),
            Arc::new(access),
            clock.clone(),
        );

        (
            Inboxed::new(
                KeepListRebuildsListener::new(rebuilds.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            rebuilds,
        )
    }

    fn running(changes: u64) -> ListRebuildDTO {
        ListRebuildDTO {
            list: "scene-catalog".to_owned(),
            listeners: vec!["catalogue-scene".to_owned()],
            feature: "scenes".to_owned(),
            shape_kept: Some(1),
            shape_wanted: 2,
            standing: Standing::Running,
            started_at: Some(clock::at(1_000)),
            started_by: StartedBy::Automatically,
            finished_at: None,
            moved_at: Some(clock::at(1_900)),
            done: 10,
            about: 100,
            failed: Vec::new(),
            failures: 0,
            changes,
        }
    }

    #[tokio::test]
    async fn a_list_rebuild_is_kept_for_the_operator() {
        // given: the listener keeping list rebuilds
        let (keeping, rebuilds) = kept();

        // when: a feature tells how a rebuild stands
        keeping
            .handle(&running(1).message(clock::at(1_950)))
            .await
            .expect("keeping a list's rebuild should succeed");

        // then: the operator sees it
        let all = rebuilds
            .all(&Agent::Local)
            .await
            .expect("the rebuilds should be found");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].rebuild, running(1));
    }

    #[tokio::test]
    async fn a_message_telling_something_else_is_refused() {
        // given: the listener keeping list rebuilds
        let (keeping, _) = kept();

        // when: it is handed a message that tells no rebuild
        let taken = keeping
            .handle(&Message::opening(
                RoutingKey::parse(CHANGED).expect("a plain key"),
                json!({ "title": "a lighthouse" }),
                clock::at(1_950),
            ))
            .await;

        // then: it refuses it
        assert!(taken.is_err());
    }
}
