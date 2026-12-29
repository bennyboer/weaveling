use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_contract::{GuestMentionToldDTO, MENTION_TOLD, MentionQuoteDTO, MentionQuotedDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{
    About, FeedbackLink, GuestLink, NotificationsCore, ProjectLink, Quote, Quoted, Recipient,
};
use speech::Language;
use transactions::Transaction;

/// Notes a notice for the address a guest without an account left, each time the guests feature tells
/// that a piece of feedback mentions them, with the one-time token their mail signs them in with.
/// It is only ever mailed, and forgotten once its mail went out or could not.
pub struct NoteGuestMentionedListener {
    notifications: NotificationsCore,
}

impl NoteGuestMentionedListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for NoteGuestMentionedListener {
    const NAME: &'static str = "note-guest-mentioned";
    const LISTENS_TO: &'static [&'static str] = &[MENTION_TOLD];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: GuestMentionToldDTO = message.payload_as()?;
        self.notifications
            .note(
                Some(&mut *transaction),
                Recipient::Address {
                    email: EmailAddress::new(&told.email)?,
                    language: told
                        .language
                        .as_deref()
                        .and_then(Language::told)
                        .unwrap_or_default(),
                },
                About::GuestMentioned {
                    guest: GuestLink::from(told.guest.as_str()),
                    project: ProjectLink::from(told.project.as_str()),
                    feedback: FeedbackLink::from(told.feedback.as_str()),
                    subject_name: told.subject_name,
                    token: told.token,
                    by: told.mentioned_by.map(AccountId::from),
                    quote: told.quote.map(crate::noting_guest_mentions::quote_of),
                },
            )
            .await?;

        Ok(())
    }
}

/// The quote a guest's mention tells, as notifications keeps it, each guest by the name the guests feature told.
fn quote_of(told: MentionQuoteDTO) -> Quote {
    Quote {
        passage: told.passage,
        said: told
            .said
            .into_iter()
            .map(|stretch| match stretch {
                MentionQuotedDTO::Text(text) => Quoted::Text(text),
                MentionQuotedDTO::Account(account) => Quoted::Account(AccountId::from(account)),
                MentionQuotedDTO::Guest(name) => Quoted::Guest(name),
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
    use eventsourcing::InMemoryEventStore;
    use guests_contract::SubjectDTO;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_contract::{AboutDTO, NOTED, NoticeEventDTO};
    use outbox::{InMemoryOutbox, Outbox};
    use serde_json::json;
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use notifications_core::AddressKey;

    use super::*;

    use notifications_core::{AccountParts, InMemoryAccountPeople, NotificationStores};

    struct Bench {
        told: Arc<InMemoryOutbox>,
        heard: Arc<FakePublisher>,
        listener: Inboxed<NoteGuestMentionedListener>,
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
                NoteGuestMentionedListener::new(notifications),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            told,
            heard,
        }
    }

    /// The guests telling that ada's piece mentions priya, a guest consenting to be told by mail.
    fn priya_told() -> Message {
        Message::opening(
            RoutingKey::parse(MENTION_TOLD).expect("a declared key"),
            json!(GuestMentionToldDTO {
                guest: "guest_priya".to_owned(),
                email: "priya@example.org".to_owned(),
                token: "guest_priya.secret".to_owned(),
                feedback: "feedback_1".to_owned(),
                project: "project_1".to_owned(),
                subject: SubjectDTO::ReadingCopy("copy_1".to_owned()),
                subject_name: "Chapters 1–3".to_owned(),
                mentioned_by: Some("account_ada".to_owned()),
                language: Some("de".to_owned()),
                quote: None,
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    /// What was noted, as it is published, in the order noted.
    async fn noted(bench: &Bench) -> Vec<NoticeEventDTO> {
        bench
            .told
            .deliver(100)
            .await
            .expect("an outbox in memory always delivers");

        bench
            .heard
            .heard()
            .iter()
            .filter(|message| message.routing.to_string() == NOTED)
            .map(|message| {
                published_in::<NoticeEventDTO>(message)
                    .expect("a noted notice is published")
                    .event
                    .body
            })
            .collect()
    }

    #[tokio::test]
    async fn a_guest_told_of_a_mention_is_noted_it_bare_once_neither_address_nor_token_going_out() {
        // given: the guests telling that ada's piece mentions priya
        let bench = a_workbench();
        let message = priya_told();

        // when: it is heard twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&message)
                .await
                .expect("messages come at least once");
        }

        // then: one notice is noted, for no account, of ada's piece on the copy priya joined
        let noted = noted(&bench).await;
        assert_eq!(
            noted,
            [NoticeEventDTO::Noted {
                account: None,
                about: AboutDTO::GuestMentioned {
                    project: "project_1".to_owned(),
                    feedback: "feedback_1".to_owned(),
                    subject_name: "Chapters 1–3".to_owned(),
                    by: Some("account_ada".to_owned()),
                },
            }],
            "a message heard before is not noted again"
        );
        // and: neither priya's address nor her token is told with it
        let published = serde_json::to_string(&noted).expect("it is written");
        assert!(!published.contains("priya@example.org"));
        assert!(!published.contains("secret"));
    }

    #[tokio::test]
    async fn a_guest_told_of_a_mention_the_listener_cannot_read_belongs_among_the_refusals() {
        // given: the listener noting guests' mentions
        let bench = a_workbench();

        // when: something else, and a mention told for no valid address, are heard
        let mut nowhere = serde_json::to_value(
            priya_told()
                .payload_as::<GuestMentionToldDTO>()
                .expect("it reads back"),
        )
        .expect("it is written");
        nowhere["email"] = json!("not an address");
        for unreadable in [
            Message::opening(
                RoutingKey::parse(MENTION_TOLD).expect("a declared key"),
                json!({ "something": "else" }),
                OffsetDateTime::UNIX_EPOCH,
            ),
            Message::opening(
                RoutingKey::parse(MENTION_TOLD).expect("a declared key"),
                nowhere,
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
    async fn only_a_guest_told_of_a_mention_is_heard() {
        // given: the listener noting guests' mentions
        let listener = a_workbench().listener;

        // then: it hears a guest told of a mention
        assert!(listener.hears(&RoutingKey::parse(MENTION_TOLD).expect("a declared key")));
        // and: not the mention itself
        assert!(
            !listener
                .hears(&RoutingKey::parse(feedback_contract::MENTIONED).expect("a declared key"))
        );
    }

    #[test]
    fn the_quote_of_a_mention_of_a_guest_is_kept_with_every_guest_by_the_name_told() {
        // given: a quote mentioning priya by her name, a guest gone, and ada
        let told = MentionQuoteDTO {
            passage: None,
            said: vec![
                MentionQuotedDTO::Guest(Some("Priya".to_owned())),
                MentionQuotedDTO::Guest(None),
                MentionQuotedDTO::Account("account_ada".to_owned()),
            ],
        };

        // when: it is taken in
        let quote = crate::noting_guest_mentions::quote_of(told);

        // then: each is kept as told
        assert_eq!(
            quote.said,
            vec![
                Quoted::Guest(Some("Priya".to_owned())),
                Quoted::Guest(None),
                Quoted::Account(AccountId::from("account_ada")),
            ]
        );
    }
}
