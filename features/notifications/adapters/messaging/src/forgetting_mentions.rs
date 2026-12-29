use async_trait::async_trait;
use feedback_contract::{DELETED, ERASED, FeedbackEventDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{FeedbackLink, NotificationsCore, Subject};
use transactions::Transaction;

/// Forgets the notices about a deleted piece of feedback, however it went: deleted by its writer or an owner,
/// swept with its reading copy, or dropped as a draft. So no mention leads to a comment that is gone.
/// A piece erased as its writer left goes the same way: its notices quote its words and name its writer,
/// which erasing took away.
pub struct ForgetNoticesOfDeletedFeedbackListener {
    notifications: NotificationsCore,
}

impl ForgetNoticesOfDeletedFeedbackListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for ForgetNoticesOfDeletedFeedbackListener {
    const NAME: &'static str = "forget-notices-of-deleted-feedback";
    const LISTENS_TO: &'static [&'static str] = &[DELETED, ERASED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let (FeedbackEventDTO::Deleted | FeedbackEventDTO::Erased) = told.event.body else {
            return Err("this tells no feedback deleted nor erased".into());
        };

        Ok(self
            .notifications
            .forget_notices_about(
                Some(transaction),
                &Subject::Feedback(FeedbackLink::from(told.aggregate.id.as_str())),
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventsourcing::{AccountId, Agent, InMemoryEventStore};
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_core::{
        About, AccountParts, AddressKey, Channel, InMemoryAccountPeople, NoticeId, ProjectLink,
        Recipient,
    };
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use super::*;

    use notifications_core::NotificationStores;

    struct Bench {
        notifications: NotificationsCore,
        listener: Inboxed<ForgetNoticesOfDeletedFeedbackListener>,
    }

    fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::new()),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: transactions.clone(),
                catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
            clock.clone(),
            AddressKey::drawn(),
        );

        Bench {
            listener: Inboxed::new(
                ForgetNoticesOfDeletedFeedbackListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
        }
    }

    impl Bench {
        /// A listed notice of the account mentioned in the piece of feedback.
        async fn mentioned(&self, account: &str, feedback: &str) -> NoticeId {
            let notice = self
                .notifications
                .note(
                    None,
                    Recipient::Account(AccountId::from(account)),
                    About::Mentioned {
                        project: ProjectLink::from("project_1"),
                        feedback: FeedbackLink::from(feedback),
                        by: AccountId::from("account_ada"),
                        as_guest_in: None,
                        quote: None,
                    },
                )
                .await
                .expect("noting should succeed")
                .expect("its project is not deleted");
            self.notifications
                .catalogue(None, &notice)
                .await
                .expect("cataloguing should succeed");

            notice
        }

        async fn is_there(&self, account: &str, notice: &NoticeId) -> bool {
            self.notifications
                .read(
                    &notice.to_string(),
                    &Agent::Account(AccountId::from(account)),
                )
                .await
                .is_ok()
        }

        async fn listed_for(&self, account: &str) -> usize {
            self.notifications
                .open_for(&Agent::Account(AccountId::from(account)), Channel::Bell)
                .await
                .expect("listing should succeed")
                .len()
        }
    }

    fn deleted(feedback: &str, body: Value) -> Message {
        told_on(DELETED, feedback, body)
    }

    fn told_on(routing: &str, feedback: &str, body: Value) -> Message {
        Message::opening(
            RoutingKey::parse(routing).expect("a declared key"),
            json!({
                "event": body,
                "aggregate": { "id": feedback, "kind": "feedback", "version": 5 },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": { "project": "project_1" },
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn a_deletion() -> Value {
        json!({ "version": 0, "name": "DELETED" })
    }

    #[tokio::test]
    async fn the_mentions_in_a_deleted_comment_are_forgotten_and_others_stay() {
        // given: bo and cy mentioned in feedback 1, and cy in feedback 2
        let bench = a_workbench();
        let bo_in_1 = bench.mentioned("account_bo", "feedback_1").await;
        let cy_in_1 = bench.mentioned("account_cy", "feedback_1").await;
        let cy_in_2 = bench.mentioned("account_cy", "feedback_2").await;

        // when: feedback 1 is deleted, told twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&deleted("feedback_1", a_deletion()))
                .await
                .expect("messages come at least once");
        }

        // then: the mentions in it are gone, events and list alike
        assert!(!bench.is_there("account_bo", &bo_in_1).await);
        assert!(!bench.is_there("account_cy", &cy_in_1).await);
        assert_eq!(bench.listed_for("account_bo").await, 0);
        // and: the mention in feedback 2 stays
        assert!(bench.is_there("account_cy", &cy_in_2).await);
        assert_eq!(bench.listed_for("account_cy").await, 1);
    }

    #[tokio::test]
    async fn the_mentions_in_an_erased_comment_are_forgotten_as_its_words_and_writer_went() {
        // given: bo mentioned in feedback 1, and in feedback 2
        let bench = a_workbench();
        let in_1 = bench.mentioned("account_bo", "feedback_1").await;
        let in_2 = bench.mentioned("account_bo", "feedback_2").await;

        // when: feedback 1 is erased, as its writer left asking for their comments to go
        let erased = told_on(
            ERASED,
            "feedback_1",
            json!({ "version": 0, "name": "ERASED" }),
        );
        assert!(bench.listener.hears(&erased.routing));
        bench
            .listener
            .handle(&erased)
            .await
            .expect("an erasure is taken in");

        // then: the mention in it is gone, and the one in feedback 2 stays
        assert!(!bench.is_there("account_bo", &in_1).await);
        assert!(bench.is_there("account_bo", &in_2).await);
        assert_eq!(bench.listed_for("account_bo").await, 1);
    }

    #[tokio::test]
    async fn what_is_no_deletion_belongs_among_the_refusals() {
        // given: bo mentioned in feedback 1
        let bench = a_workbench();
        let notice = bench.mentioned("account_bo", "feedback_1").await;

        // when: something other than a deletion is heard on its key
        let heard = bench
            .listener
            .handle(&deleted(
                "feedback_1",
                json!({ "version": 0, "name": "SUBMITTED" }),
            ))
            .await;

        // then: it is refused
        assert!(heard.is_err());
        // and: the mention stays
        assert!(bench.is_there("account_bo", &notice).await);
    }

    #[tokio::test]
    async fn only_feedback_deleted_is_heard() {
        // given: the listener forgetting mentions
        let listener = a_workbench().listener;

        // then: it hears feedback deleted
        assert!(listener.hears(&RoutingKey::parse(DELETED).expect("a declared key")));
        // and: not a mention
        assert!(
            !listener
                .hears(&RoutingKey::parse(feedback_contract::MENTIONED).expect("a declared key"))
        );
    }
}
