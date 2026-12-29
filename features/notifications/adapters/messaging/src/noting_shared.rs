use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use guests_contract::{
    GuestInvitationEventDTO, ISSUED, PublishedMeantDTO, SHARED_AGAIN, SubjectDTO,
};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{
    About, GuestInvitationLink, NotificationsCore, ProjectLink, ReadingCopyLink, Recipient,
    Sharable, Shared,
};
use projects_contract::context::PROJECT;
use speech::Language;
use transactions::Transaction;

use crate::noting::AN_ACCOUNT;

/// Notes a notice for the account a link was made for, or the one at the address it was made for,
/// each time it is issued or shared again, leading to the link and naming its project and who shares it;
/// or, for an address belonging to no account, one for the bare address,
/// which is only ever mailed and forgotten once its mail went out or could not.
pub struct NoteSharedWithYouListener {
    notifications: NotificationsCore,
}

/// Whom a link shared was made for: an address, perhaps an account's, or an account itself.
enum Meant {
    Address(EmailAddress),
    Account(AccountId),
}

impl NoteSharedWithYouListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for NoteSharedWithYouListener {
    const NAME: &'static str = "note-shared-with-you";
    const LISTENS_TO: &'static [&'static str] = &[ISSUED, SHARED_AGAIN];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        let (GuestInvitationEventDTO::Issued {
            subject: SubjectDTO::ReadingCopy(reading_copy),
            meant,
            asks_password,
            token,
            forget_token,
            subject_name,
            open_until,
            language,
        }
        | GuestInvitationEventDTO::SharedAgain {
            subject: SubjectDTO::ReadingCopy(reading_copy),
            meant,
            asks_password,
            token,
            forget_token,
            subject_name,
            open_until,
            language,
        }) = told.event.body
        else {
            return Err("this tells no invitation issued or shared again".into());
        };
        let (meant_for, forget_token) = match meant {
            PublishedMeantDTO::Anyone { .. } => return Ok(()),
            PublishedMeantDTO::Address { email } => (
                Meant::Address(EmailAddress::new(&email)?),
                Some(
                    forget_token
                        .ok_or("a link made for an address tells no token to forget with")?,
                ),
            ),
            PublishedMeantDTO::Account { account } => {
                (Meant::Account(AccountId::from(account.as_str())), None)
            }
        };
        let token = token.ok_or("a link made for someone tells no token")?;
        let project = told
            .context
            .get(PROJECT)
            .ok_or("an invitation tells no project")?;
        let open_until = match open_until {
            Some(until) => {
                Some(clock::text::read(&until).ok_or("an invitation is open until no time")?)
            }
            None => None,
        };
        let for_account = matches!(meant_for, Meant::Account(_));
        let recipient = match meant_for {
            Meant::Account(account) => Recipient::Account(account),
            Meant::Address(email) => {
                match self.notifications.account_at(transaction, &email).await? {
                    Some(account) => Recipient::Account(account),
                    None => Recipient::Address {
                        email,
                        language: language
                            .as_deref()
                            .and_then(Language::told)
                            .unwrap_or_default(),
                    },
                }
            }
        };
        let by = (told.agent.kind == AN_ACCOUNT)
            .then_some(told.agent.id)
            .flatten()
            .map(AccountId::from);

        let about = About::SharedWithYou {
            project: ProjectLink::from(project.as_str()),
            shared: Shared {
                what: Sharable::ReadingCopy(ReadingCopyLink::from(reading_copy.as_str())),
                name: subject_name,
                open_until,
            },
            invitation: GuestInvitationLink::from(told.aggregate.id.as_str()),
            token,
            forget_token,
            asks_password,
            by,
            for_account,
        };

        self.notifications
            .note(Some(transaction), recipient, about)
            .await?;

        Ok(())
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
    use notifications_core::{AccountParts, AddressKey, InMemoryAccountPeople, Person};
    use outbox::{InMemoryOutbox, Outbox};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use super::*;

    use notifications_core::NotificationStores;

    struct Bench {
        told: Arc<InMemoryOutbox>,
        heard: Arc<FakePublisher>,
        notifications: NotificationsCore,
        listener: Inboxed<NoteSharedWithYouListener>,
    }

    async fn a_workbench() -> Bench {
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
        notifications
            .remember_person(
                None,
                &Person {
                    account: AccountId::from("account_lena"),
                    name: "Lena".to_owned(),
                    email: EmailAddress::new("lena@example.org").expect("an address is fine"),
                },
            )
            .await
            .expect("remembering should succeed");

        Bench {
            listener: Inboxed::new(
                NoteSharedWithYouListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
            told,
            heard,
        }
    }

    fn issued(body: Value, agent: Value, context: Value) -> Message {
        told(ISSUED, "ISSUED", body, agent, context)
    }

    fn told(key: &str, name: &str, body: Value, agent: Value, context: Value) -> Message {
        let mut event = json!({
            "version": 0,
            "name": name,
            "subject": "reading_copy:copy_1",
            "subject_name": "Draft",
        });
        event
            .as_object_mut()
            .expect("an event is an object")
            .extend(body.as_object().expect("a body is an object").clone());

        Message::opening(
            RoutingKey::parse(key).expect("a declared key"),
            json!({
                "event": event,
                "aggregate": { "id": "guest_invitation_1", "kind": "guest-invitation", "version": 1 },
                "agent": agent,
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": context,
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn for_address(email: &str) -> Value {
        json!({
            "for": "address",
            "email": email,
            "asks_password": false,
            "token": "token_for_lena",
            "forget_token": "forget_token",
            "open_until": "2026-12-17T23:00:00Z",
        })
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

    #[tokio::test]
    async fn the_account_at_the_address_is_noted_it_once_with_the_link_and_who_shares_it() {
        // given: ada making a link for lena's address, typed loosely, in project 1
        let bench = a_workbench().await;
        let message = issued(for_address("Lena@Example.org"), ada(), in_project_1());

        // when: it is heard twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&message)
                .await
                .expect("messages come at least once");
        }

        // then: lena's account is noted it once, leading to the link, by ada
        assert_eq!(
            noted(&bench).await,
            [(
                "account_lena".to_owned(),
                About::SharedWithYou {
                    project: ProjectLink::from("project_1"),
                    shared: Shared {
                        what: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
                        name: "Draft".to_owned(),
                        open_until: clock::text::read("2026-12-17T23:00:00Z")
                    },
                    invitation: GuestInvitationLink::from("guest_invitation_1"),
                    token: "token_for_lena".to_owned(),
                    forget_token: Some("forget_token".to_owned()),
                    asks_password: false,
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                }
            )],
            "a message heard before is not noted again"
        );
    }

    #[tokio::test]
    async fn the_account_a_link_was_made_for_is_noted_it_once_with_no_way_to_forget_it() {
        // given: ada making a link for marta's account, which the listener knows no address of
        let bench = a_workbench().await;
        let message = issued(
            json!({
                "for": "account",
                "account": "account_marta",
                "asks_password": false,
                "token": "token_for_marta",
                "open_until": "2026-12-17T23:00:00Z",
            }),
            ada(),
            in_project_1(),
        );

        // when: it is heard twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&message)
                .await
                .expect("messages come at least once");
        }

        // then: marta's account is noted it once, leading to the link, by ada, with nothing to forget
        assert_eq!(
            noted(&bench).await,
            [(
                "account_marta".to_owned(),
                About::SharedWithYou {
                    project: ProjectLink::from("project_1"),
                    shared: Shared {
                        what: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
                        name: "Draft".to_owned(),
                        open_until: clock::text::read("2026-12-17T23:00:00Z")
                    },
                    invitation: GuestInvitationLink::from("guest_invitation_1"),
                    token: "token_for_marta".to_owned(),
                    forget_token: None,
                    asks_password: false,
                    by: Some(AccountId::from("account_ada")),
                    for_account: true,
                }
            )],
            "a message heard before is not noted again"
        );
        // and: no bare address is noted it
        assert!(noted_for_bare_addresses(&bench).await.is_empty());
    }

    /// What was noted for bare addresses, in the order noted; their addresses never go out.
    async fn noted_for_bare_addresses(bench: &Bench) -> Vec<NoticeEventDTO> {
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
            .filter(|noted| matches!(noted, NoticeEventDTO::Noted { account: None, .. }))
            .collect()
    }

    #[tokio::test]
    async fn an_address_of_no_account_is_noted_it_bare_once_and_its_address_never_goes_out() {
        // given: ada making a link for tomas, whose address belongs to no account
        let bench = a_workbench().await;
        let message = issued(for_address("tomas@example.net"), ada(), in_project_1());

        // when: it is heard twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&message)
                .await
                .expect("messages come at least once");
        }

        // then: one notice is noted, for no account
        let bare = noted_for_bare_addresses(&bench).await;
        assert_eq!(bare.len(), 1, "a message heard before is not noted again");
        // and: tomas's address is not told with it
        assert!(
            !serde_json::to_string(&bare)
                .expect("it is written")
                .contains("tomas")
        );
        // and: no account is noted it
        assert!(noted(&bench).await.is_empty());
    }

    #[tokio::test]
    async fn a_link_passed_on_by_hand_notes_nothing() {
        // given: the listener noting what is shared
        let bench = a_workbench().await;

        // when: a link passed on by hand is heard
        bench
            .listener
            .handle(&issued(
                json!({ "for": "anyone", "purpose": "Writing group", "asks_password": false }),
                ada(),
                in_project_1(),
            ))
            .await
            .expect("there is nobody to tell");

        // then: nothing is noted
        assert!(noted(&bench).await.is_empty());
        assert!(noted_for_bare_addresses(&bench).await.is_empty());
    }

    #[tokio::test]
    async fn an_issued_link_the_listener_cannot_read_belongs_among_the_refusals() {
        // given: the listener noting what is shared
        let bench = a_workbench().await;

        // when: a link for an address without its token, one in no project, and something else are heard
        for unreadable in [
            issued(
                json!({ "for": "address", "email": "lena@example.org", "asks_password": false }),
                ada(),
                in_project_1(),
            ),
            issued(for_address("lena@example.org"), ada(), json!({})),
            Message::opening(
                RoutingKey::parse(ISSUED).expect("a declared key"),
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
    async fn a_link_shared_again_is_noted_again() {
        // given: lena noted a link ada made for her address
        let bench = a_workbench().await;
        bench
            .listener
            .handle(&issued(
                for_address("lena@example.org"),
                ada(),
                in_project_1(),
            ))
            .await
            .expect("hearing it should succeed");

        // when: ada shares it with her again
        bench
            .listener
            .handle(&told(
                SHARED_AGAIN,
                "SHARED_AGAIN",
                for_address("lena@example.org"),
                ada(),
                in_project_1(),
            ))
            .await
            .expect("hearing it should succeed");

        // then: lena's account is noted it again, as it is news again
        let noted = noted(&bench).await;
        assert_eq!(noted.len(), 2);
        assert_eq!(noted[0], noted[1]);
    }

    #[tokio::test]
    async fn only_an_invitation_issued_or_shared_again_is_heard() {
        // given: the listener noting what is shared
        let listener = a_workbench().await.listener;

        // then: it hears an invitation issued, and one shared again
        assert!(listener.hears(&RoutingKey::parse(ISSUED).expect("a declared key")));
        assert!(listener.hears(&RoutingKey::parse(SHARED_AGAIN).expect("a declared key")));
        // and: not one withdrawn
        assert!(
            !listener
                .hears(&RoutingKey::parse(guests_contract::WITHDRAWN).expect("a declared key"))
        );
    }
}
