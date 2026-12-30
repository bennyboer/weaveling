use async_trait::async_trait;
use inbox::KeptHandler;
use messaging::{Failure, ListenerName, Message};
use rebuilds_support::{CHANGED, Standing};
use refusals_core::RefusalsCore;
use transactions::Transaction;

/// Keeps when the last finished rebuild of each list started, for the listeners that keep the list.
/// What those listeners refused before then is settled, as the rebuild wrote every entry again.
/// A rebuild that runs, waits, or never started changes nothing.
pub struct RememberRebuildsListener {
    refusals: RefusalsCore,
}

impl RememberRebuildsListener {
    pub fn new(refusals: RefusalsCore) -> Self {
        Self { refusals }
    }
}

#[async_trait]
impl KeptHandler for RememberRebuildsListener {
    const NAME: &'static str = "refusals-remember-rebuilds";
    const LISTENS_TO: &'static [&'static str] = &[CHANGED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let rebuild = rebuilds_support::list_rebuild_in(message)?;
        let (Standing::UpToDate, Some(started_at), Some(_)) =
            (&rebuild.standing, rebuild.started_at, rebuild.finished_at)
        else {
            return Ok(());
        };
        let listeners = rebuild
            .listeners
            .iter()
            .map(|listener| ListenerName::parse(listener))
            .collect::<Result<Vec<_>, _>>()?;
        self.refusals
            .remember_rebuilt(Some(transaction), &listeners, started_at)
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
    use messaging::{FakePublisher, Listener, RoutingKey};
    use outbox::InMemoryOutbox;
    use rebuilds_support::{ListRebuildDTO, StartedBy};
    use refusals_catalog::InMemoryRefusalCatalog;
    use refusals_core::{GivenUp, RefusalCatalog, RefusalFilter, RefusalId, RefusalsStores};
    use serde_json::json;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::OutboxRedelivering;

    struct Remembering {
        catalog: Arc<dyn RefusalCatalog>,
        listener: Inboxed<RememberRebuildsListener>,
    }

    impl Remembering {
        async fn with_a_refusal_of(listener: &str, occurred: i64) -> Self {
            let catalog: Arc<dyn RefusalCatalog> = Arc::new(InMemoryRefusalCatalog::new());
            let transactions = Arc::new(InMemoryTransactions::new());
            let clock = Arc::new(FixedClock::new(clock::at(5_000)));
            let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new())).without_accounts();
            let outbox = Arc::new(InMemoryOutbox::new(
                Arc::new(FakePublisher::default()),
                clock.clone(),
            ));
            let refusals = RefusalsCore::new(
                RefusalsStores {
                    transactions: transactions.clone(),
                    catalog: catalog.clone(),
                },
                Arc::new(OutboxRedelivering::new(outbox)),
                access.clone(),
                Arc::new(access),
                clock.clone(),
            );

            let mut transaction = transactions
                .begin()
                .await
                .expect("beginning should succeed");
            catalog
                .keep(
                    &mut transaction,
                    RefusalId::generate(clock::at(occurred + 1)),
                    &GivenUp {
                        listener: ListenerName::parse(listener).expect("a plain name is fine"),
                        message: Message::opening(
                            RoutingKey::parse("scene.captured").expect("a plain key is fine"),
                            json!({ "title": "a harbour" }),
                            clock::at(occurred),
                        ),
                        attempts: 5,
                        why: "the scene had not landed".to_owned(),
                        at: clock::at(occurred + 1),
                    },
                )
                .await
                .expect("keeping should succeed");
            transaction
                .finish()
                .await
                .expect("finishing should succeed");

            Self {
                catalog,
                listener: Inboxed::new(
                    RememberRebuildsListener::new(refusals),
                    transactions,
                    Arc::new(InMemoryInbox::new(clock)),
                ),
            }
        }

        async fn settled(&self) -> i64 {
            self.catalog
                .found(&RefusalFilter::default(), clock::at(5_000), 10)
                .await
                .expect("finding the refusals should succeed")
                .settled
        }
    }

    fn finished() -> ListRebuildDTO {
        ListRebuildDTO {
            list: "scene-catalog".to_owned(),
            listeners: vec!["catalogue-scene".to_owned()],
            feature: "scenes".to_owned(),
            shape_kept: Some(4),
            shape_wanted: 4,
            standing: Standing::UpToDate,
            started_at: Some(clock::at(2_000)),
            started_by: StartedBy::Automatically,
            finished_at: Some(clock::at(3_000)),
            moved_at: Some(clock::at(3_000)),
            done: 10,
            about: 10,
            failed: Vec::new(),
            failures: 0,
            changes: 9,
        }
    }

    #[tokio::test]
    async fn a_finished_rebuild_settles_what_its_listeners_refused_before_it_started() {
        // given: a refusal of a listener keeping the list, before the rebuild started
        let remembering = Remembering::with_a_refusal_of("catalogue-scene", 1_000).await;

        // when: the rebuild is told finished
        remembering
            .listener
            .handle(&finished().message(clock::at(3_000)))
            .await
            .expect("remembering should succeed");

        // then: the refusal is settled
        assert_eq!(remembering.settled().await, 1);
    }

    #[tokio::test]
    async fn what_was_refused_after_the_rebuild_started_stays_open() {
        // given: a refusal of a listener keeping the list, after the rebuild started
        let remembering = Remembering::with_a_refusal_of("catalogue-scene", 2_500).await;

        // when: the rebuild is told finished
        remembering
            .listener
            .handle(&finished().message(clock::at(3_000)))
            .await
            .expect("remembering should succeed");

        // then: it stays open
        assert_eq!(remembering.settled().await, 0);
    }

    #[tokio::test]
    async fn a_rebuild_running_waiting_or_never_started_settles_nothing() {
        // given: a refusal of a listener keeping the list, long before
        let remembering = Remembering::with_a_refusal_of("catalogue-scene", 1_000).await;

        // when: the rebuild is told running, waiting, and as never started
        for rebuild in [
            ListRebuildDTO {
                standing: Standing::Running,
                finished_at: None,
                ..finished()
            },
            ListRebuildDTO {
                standing: Standing::Waiting {
                    owner: "projects".to_owned(),
                },
                finished_at: None,
                ..finished()
            },
            ListRebuildDTO {
                shape_kept: None,
                started_at: None,
                started_by: StartedBy::Nobody,
                finished_at: None,
                ..finished()
            },
        ] {
            remembering
                .listener
                .handle(&rebuild.message(clock::at(3_000)))
                .await
                .expect("hearing it should succeed");
        }

        // then: nothing is settled
        assert_eq!(remembering.settled().await, 0);
    }
}
