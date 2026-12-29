use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use inbox::KeptHandler;
use invitations_contract::{ISSUED, InvitationEventDTO, ScopeDTO, role};
use messaging::{Failure, Message};
use notifications_core::{
    About, InvitationLink, InvitedInto, NotificationsCore, ProjectLink, Recipient, Role,
};
use speech::Language;
use transactions::Transaction;

use crate::noting::AN_ACCOUNT;

/// Notes an invitation for whoever its address is, leading to its link.
/// Into a project, it is noted for the account at the address, as its settings say,
/// or for the bare address. Into the instance, it is noted only for an address of no account,
/// as accounts declines it for one that has an account.
pub struct NoteInvitedListener {
    notifications: NotificationsCore,
}

impl NoteInvitedListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for NoteInvitedListener {
    const NAME: &'static str = "note-invited";
    const LISTENS_TO: &'static [&'static str] = &[ISSUED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<InvitationEventDTO>(message)?;
        let InvitationEventDTO::Issued {
            to,
            token,
            scope,
            for_account,
            ..
        } = told.event.body
        else {
            return Err("this tells no invitation issued".into());
        };
        let token = token.ok_or("an invitation issued tells no token")?;
        let into = match scope {
            ScopeDTO::Instance => InvitedInto::Instance,
            ScopeDTO::Project { project, role } => InvitedInto::Project {
                project: ProjectLink::from(project.as_str()),
                role: crate::noting_invited::to_role(&role)
                    .ok_or("an invitation is into a project as no role there is")?,
            },
        };
        let email = EmailAddress::new(&to)?;
        let picked = for_account.as_deref().map(AccountId::from);
        let account = match &picked {
            Some(picked) => Some(picked.clone()),
            None => self.notifications.account_at(transaction, &email).await?,
        };
        let by = (told.agent.kind == AN_ACCOUNT)
            .then_some(told.agent.id)
            .flatten()
            .map(AccountId::from);
        let into_a_project = matches!(into, InvitedInto::Project { .. });

        let about = About::Invited {
            into,
            invitation: InvitationLink::from(told.aggregate.id.as_str()),
            token,
            by: by.clone(),
            for_account: picked.is_some(),
        };

        let recipient = match (account, into_a_project) {
            (Some(account), true) => Recipient::Account(account),
            (Some(_), false) => return Ok(()),
            (None, _) => Recipient::Address {
                email,
                language: match &by {
                    Some(by) => self
                        .notifications
                        .language_of(transaction, by)
                        .await?
                        .unwrap_or_default(),
                    None => Language::English,
                },
            },
        };
        self.notifications
            .note(Some(transaction), recipient, about)
            .await?;

        Ok(())
    }
}

fn to_role(named: &str) -> Option<Role> {
    match named {
        role::OWNER => Some(Role::Owner),
        role::AUTHOR => Some(Role::Author),
        role::READER => Some(Role::Reader),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventpublishing::published_in;
    use eventsourcing::{Agent, AggregateId, EventStore, InMemoryEventStore, Version};
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_contract::{NOTED, NoticeEventDTO};
    use notifications_core::{
        AccountParts, AddressKey, InMemoryAccountPeople, KIND, NoticeEvent, Person, SpokenLanguage,
    };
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
        notices: Arc<InMemoryEventStore<NoticeEvent>>,
        listener: Inboxed<NoteInvitedListener>,
    }

    async fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let heard = Arc::new(FakePublisher::default());
        let told = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let transactions = Arc::new(InMemoryTransactions::new());
        let notices = Arc::new(InMemoryEventStore::enqueuing_to(
            told.clone(),
            crate::message_for,
        ));
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: notices.clone(),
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
                NoteInvitedListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
            notices,
            told,
            heard,
        }
    }

    fn issued(to: &str, scope: Value, token: Option<&str>) -> Message {
        let mut event = json!({
            "version": 0,
            "name": "ISSUED",
            "to": to,
            "digest": "ab12",
            "until": "1970-01-08T00:00:00Z",
            "scope": scope,
            "by_an_operator": false,
        });
        if let Some(token) = token {
            event["token"] = json!(token);
        }

        Message::opening(
            RoutingKey::parse(ISSUED).expect("a declared key"),
            json!({
                "event": event,
                "aggregate": { "id": "invitation_1", "kind": "invitation", "version": 1 },
                "agent": { "kind": "account", "id": "account_ada" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": {},
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn into_project_1() -> Value {
        json!({ "kind": "project", "project": "project_1", "role": "author" })
    }

    fn into_the_instance() -> Value {
        json!({ "kind": "instance" })
    }

    async fn heard_twice(bench: &Bench, message: &Message) {
        for _ in 0..2 {
            bench
                .listener
                .handle(message)
                .await
                .expect("messages come at least once");
        }
    }

    /// Each notice noted, as its id and its account, none for a bare address, in the order noted.
    async fn noted(bench: &Bench) -> Vec<(String, Option<String>)> {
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
            .filter_map(|message| {
                let published =
                    published_in::<NoticeEventDTO>(message).expect("a noted notice is published");
                match published.event.body {
                    NoticeEventDTO::Noted { account, .. } => {
                        Some((published.aggregate.id, account))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    #[tokio::test]
    async fn an_invitation_into_a_project_is_noted_once_for_the_account_at_its_address() {
        // given: ada inviting lena's address, typed loosely, into project 1 as an author
        let bench = a_workbench().await;

        // when: it is heard twice
        heard_twice(
            &bench,
            &issued("Lena@Example.org", into_project_1(), Some("token_1")),
        )
        .await;

        // then: lena's account is noted it once
        let noted = noted(&bench).await;
        assert_eq!(noted.len(), 1, "a message heard before is not noted again");
        assert_eq!(noted[0].1.as_deref(), Some("account_lena"));
        // and: it leads to the link, into which project as what, by ada
        let standing = bench
            .notifications
            .read(
                &noted[0].0,
                &Agent::Account(AccountId::from("account_lena")),
            )
            .await
            .expect("the notice is lena's to read");
        assert_eq!(
            standing.state.about(),
            &About::Invited {
                into: InvitedInto::Project {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                },
                invitation: InvitationLink::from("invitation_1"),
                token: "token_1".to_owned(),
                by: Some(AccountId::from("account_ada")),
                for_account: false,
            }
        );
    }

    #[tokio::test]
    async fn an_invitation_made_for_an_account_picked_is_noted_for_that_account_as_picked() {
        // given: ada picking marta's account, issued to the address it is known by, which notifications knows not
        let bench = a_workbench().await;
        let mut message = issued("marta@example.org", into_project_1(), Some("token_1"));
        message.payload["event"]["for_account"] = json!("account_marta");

        // when: it is heard twice
        heard_twice(&bench, &message).await;

        // then: marta's account is noted it once, as picked by its name
        let noted = noted(&bench).await;
        assert_eq!(noted.len(), 1, "a message heard before is not noted again");
        assert_eq!(noted[0].1.as_deref(), Some("account_marta"));
        let standing = bench
            .notifications
            .read(
                &noted[0].0,
                &Agent::Account(AccountId::from("account_marta")),
            )
            .await
            .expect("the notice is marta's to read");
        assert!(matches!(
            standing.state.about(),
            About::Invited {
                for_account: true,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn an_invitation_for_an_address_of_no_account_goes_out_in_the_language_of_whoever_invited()
     {
        // given: ada, who speaks German, inviting tomas, whose address belongs to no account
        let bench = a_workbench().await;
        bench
            .notifications
            .remember_language(
                None,
                &SpokenLanguage {
                    account: AccountId::from("account_ada"),
                    version: Version::of(2),
                    language: Language::German,
                },
            )
            .await
            .expect("remembering should succeed");

        // when: it is heard
        heard_twice(
            &bench,
            &issued("tomas@example.net", into_the_instance(), Some("token_1")),
        )
        .await;

        // then: it is noted for his bare address, to be mailed in German
        let (notice, _) = noted(&bench).await.remove(0);
        let recorded = bench
            .notices
            .read_from(None, &AggregateId::from(notice), KIND, Version::of(1))
            .await
            .expect("reading should succeed");
        let NoticeEvent::Noted { recipient, .. } = &recorded[0].event else {
            panic!("a notice begins noted");
        };
        assert_eq!(
            recipient,
            &Recipient::Address {
                email: EmailAddress::new("tomas@example.net").expect("an address is fine"),
                language: Language::German,
            }
        );
    }

    #[tokio::test]
    async fn an_invitation_for_an_address_of_no_account_is_noted_bare_once_whatever_it_is_into() {
        for scope in [into_project_1(), into_the_instance()] {
            // given: ada inviting tomas, whose address belongs to no account
            let bench = a_workbench().await;

            // when: it is heard twice
            heard_twice(&bench, &issued("tomas@example.net", scope, Some("token_1"))).await;

            // then: one notice is noted, for no account
            let noted = noted(&bench).await;
            assert_eq!(noted.len(), 1, "a message heard before is not noted again");
            assert_eq!(noted[0].1, None);
        }
    }

    #[tokio::test]
    async fn an_invitation_into_the_instance_for_an_address_of_an_account_notes_nothing() {
        // given: ada inviting the address of lena, who has an account, into the instance
        let bench = a_workbench().await;

        // when: it is heard
        heard_twice(
            &bench,
            &issued("lena@example.org", into_the_instance(), Some("token_1")),
        )
        .await;

        // then: nothing is noted, as accounts declines it
        assert!(noted(&bench).await.is_empty());
    }

    #[tokio::test]
    async fn an_issued_invitation_the_listener_cannot_read_belongs_among_the_refusals() {
        // given: the listener noting invitations
        let bench = a_workbench().await;

        // when: one without its token, one as a role there is not, and something else are heard
        for unreadable in [
            issued("lena@example.org", into_project_1(), None),
            issued(
                "lena@example.org",
                json!({ "kind": "project", "project": "project_1", "role": "jester" }),
                Some("token_1"),
            ),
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
}
