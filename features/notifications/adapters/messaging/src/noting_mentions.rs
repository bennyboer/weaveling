use async_trait::async_trait;
use eventsourcing::AccountId;
use feedback_contract::{FeedbackEventDTO, MENTIONED, QuoteDTO, QuotedDTO, SharedSubjectDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{
    About, FeedbackLink, NotificationsCore, ProjectLink, Quote, Quoted, ReadingCopyLink, Recipient,
    Sharable,
};
use projects_contract::context::PROJECT;
use transactions::Transaction;

use crate::noting::AN_ACCOUNT;

/// Notes a notice for each account a piece of feedback newly mentions,
/// naming the piece, its project and whoever wrote it,
/// and, for an account that reads it as a guest, what is shared with it to read it in.
pub struct NoteMentionedListener {
    notifications: NotificationsCore,
}

impl NoteMentionedListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for NoteMentionedListener {
    const NAME: &'static str = "note-mentioned";
    const LISTENS_TO: &'static [&'static str] = &[MENTIONED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let FeedbackEventDTO::Mentioned {
            accounts,
            accounts_as_guests,
            quote,
            ..
        } = told.event.body
        else {
            return Err("a mention tells nobody mentioned".into());
        };
        let project = told
            .context
            .get(PROJECT)
            .ok_or("a mention tells no project")?;
        let by = (told.agent.kind == AN_ACCOUNT)
            .then_some(told.agent.id)
            .flatten()
            .ok_or("a mention is made by no account")?;
        let quote = quote.map(crate::noting_mentions::quote_of);

        for account in accounts {
            let as_guest_in = accounts_as_guests
                .iter()
                .find(|as_guest| as_guest.account == account)
                .map(|as_guest| match &as_guest.subject {
                    SharedSubjectDTO::ReadingCopy(copy) => {
                        Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                    }
                });
            self.notifications
                .note(
                    Some(&mut *transaction),
                    Recipient::Account(AccountId::from(account)),
                    About::Mentioned {
                        project: ProjectLink::from(project.as_str()),
                        feedback: FeedbackLink::from(told.aggregate.id.as_str()),
                        by: AccountId::from(by.as_str()),
                        as_guest_in,
                        quote: quote.clone(),
                    },
                )
                .await?;
        }

        Ok(())
    }
}

/// The quote a mention tells, as notifications keeps it; a guest mentioned goes unnamed, as notifications knows no guest.
fn quote_of(told: QuoteDTO) -> Quote {
    Quote {
        passage: told.passage,
        said: told
            .said
            .into_iter()
            .map(|stretch| match stretch {
                QuotedDTO::Text(text) => Quoted::Text(text),
                QuotedDTO::Account(account) => Quoted::Account(AccountId::from(account)),
                QuotedDTO::Guest(_) => Quoted::Guest(None),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventpublishing::published_in;
    use eventsourcing::{Agent, InMemoryEventStore};
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_contract::{NOTED, NoticeEventDTO};
    use outbox::{InMemoryOutbox, Outbox};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use notifications_core::AddressKey;

    use super::*;

    use notifications_core::{AccountParts, InMemoryAccountPeople, NotificationStores};

    struct Bench {
        told: Arc<InMemoryOutbox>,
        heard: Arc<FakePublisher>,
        notifications: NotificationsCore,
        listener: Inboxed<NoteMentionedListener>,
    }

    fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let heard = Arc::new(FakePublisher::default());
        let told = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let transactions = Arc::new(InMemoryTransactions::new());
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::enqueuing_to(
                    told.clone(),
                    crate::message_for,
                )),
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
                NoteMentionedListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
            told,
            heard,
        }
    }

    fn mentioning(accounts: &[&str], agent: Value, context: Value) -> Message {
        Message::opening(
            RoutingKey::parse(MENTIONED).expect("a declared key"),
            json!({
                "event": { "version": 0, "name": "MENTIONED", "accounts": accounts, "guests": [] },
                "aggregate": { "id": "feedback_1", "kind": "feedback", "version": 3 },
                "agent": agent,
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": context,
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn ada() -> Value {
        json!({ "kind": "account", "id": "account_ada" })
    }

    fn in_project_1() -> Value {
        json!({ "project": "project_1" })
    }

    /// Whom a notice was noted for, and what about, in the order noted.
    async fn noted(bench: &Bench) -> Vec<(String, About)> {
        bench
            .told
            .deliver(100)
            .await
            .expect("an outbox in memory always delivers");
        let mut noted = Vec::new();
        for message in bench.heard.heard() {
            if message.routing.to_string() != NOTED {
                continue;
            }
            let published =
                published_in::<NoticeEventDTO>(&message).expect("a noted notice is published");
            let NoticeEventDTO::Noted {
                account: Some(account),
                ..
            } = published.event.body
            else {
                continue;
            };
            let standing = bench
                .notifications
                .read(
                    &published.aggregate.id,
                    &Agent::Account(AccountId::from(account.as_str())),
                )
                .await
                .expect("the notice is its account's to read");
            noted.push((account, standing.state.about().clone()));
        }

        noted
    }

    fn mentioned_by_ada() -> About {
        About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: None,
            quote: None,
        }
    }

    #[tokio::test]
    async fn everyone_mentioned_is_noted_it_once_with_the_comment_and_who_wrote_it() {
        // given: ada mentioning bo and cy in a comment in project 1
        let bench = a_workbench();
        let message = mentioning(&["account_bo", "account_cy"], ada(), in_project_1());

        // when: it is heard twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&message)
                .await
                .expect("messages come at least once");
        }

        // then: bo and cy are each noted it once, with the comment and who wrote it
        assert_eq!(
            noted(&bench).await,
            [
                ("account_bo".to_owned(), mentioned_by_ada()),
                ("account_cy".to_owned(), mentioned_by_ada()),
            ],
            "a message heard before is not noted again"
        );
    }

    #[tokio::test]
    async fn an_account_reading_as_a_guest_is_noted_the_copy_shared_with_it() {
        // given: ada mentioning bo, in the project, and marta, reading as a guest in the loom's copy
        let bench = a_workbench();
        let message = Message::opening(
            RoutingKey::parse(MENTIONED).expect("a declared key"),
            json!({
                "event": {
                    "version": 0,
                    "name": "MENTIONED",
                    "accounts": ["account_bo", "account_marta"],
                    "guests": [],
                    "accounts_as_guests": [
                        { "account": "account_marta", "subject": { "kind": "reading-copy", "id": "copy_1" } },
                    ],
                },
                "aggregate": { "id": "feedback_1", "kind": "feedback", "version": 3 },
                "agent": ada(),
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": in_project_1(),
            }),
            OffsetDateTime::UNIX_EPOCH,
        );

        // when: it is heard
        bench
            .listener
            .handle(&message)
            .await
            .expect("a mention is taken in");

        // then: bo is noted it in the project, and marta in the copy shared with her
        assert_eq!(
            noted(&bench).await,
            [
                ("account_bo".to_owned(), mentioned_by_ada()),
                (
                    "account_marta".to_owned(),
                    About::Mentioned {
                        project: ProjectLink::from("project_1"),
                        feedback: FeedbackLink::from("feedback_1"),
                        by: AccountId::from("account_ada"),
                        as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
                        quote: None,
                    }
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_mention_the_listener_cannot_read_belongs_among_the_refusals() {
        // given: the listener noting mentions
        let bench = a_workbench();

        // when: a mention made by no account, one in no project, and something else are heard
        for unreadable in [
            mentioning(&["account_bo"], json!({ "kind": "system" }), in_project_1()),
            mentioning(&["account_bo"], ada(), json!({})),
            Message::opening(
                RoutingKey::parse(MENTIONED).expect("a declared key"),
                json!({ "something": "else" }),
                OffsetDateTime::UNIX_EPOCH,
            ),
        ] {
            // then: it is refused
            assert!(bench.listener.handle(&unreadable).await.is_err());
        }
        // and: nothing is noted
        assert!(noted(&bench).await.is_empty());
    }

    #[tokio::test]
    async fn only_a_mention_is_heard() {
        // given: the listener noting mentions
        let listener = a_workbench().listener;

        // then: it hears a mention
        assert!(listener.hears(&RoutingKey::parse(MENTIONED).expect("a declared key")));
        // and: not feedback submitted
        assert!(
            !listener
                .hears(&RoutingKey::parse(feedback_contract::SUBMITTED).expect("a declared key"))
        );
    }

    #[test]
    fn the_quote_of_a_mention_is_kept_with_its_accounts_and_every_guest_unnamed() {
        // given: a quote on a passage, mentioning bo and a guest
        let told = QuoteDTO {
            passage: Some("The shuttle flew.".to_owned()),
            said: vec![
                QuotedDTO::Account("account_bo".to_owned()),
                QuotedDTO::Text(" and ".to_owned()),
                QuotedDTO::Guest("guest_priya".to_owned()),
            ],
        };

        // when: it is taken in
        let quote = crate::noting_mentions::quote_of(told);

        // then: bo is kept as his account, the guest unnamed
        assert_eq!(
            quote,
            Quote {
                passage: Some("The shuttle flew.".to_owned()),
                said: vec![
                    Quoted::Account(AccountId::from("account_bo")),
                    Quoted::Text(" and ".to_owned()),
                    Quoted::Guest(None),
                ],
            }
        );
    }
}
