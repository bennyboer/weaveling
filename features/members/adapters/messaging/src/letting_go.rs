use accounts_contract::{AccountEventDTO, DELETED};
use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use members_core::MembersCore;
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct LetGoOfDeletedAccountListener {
    members: MembersCore,
}

impl LetGoOfDeletedAccountListener {
    pub fn new(members: MembersCore) -> Self {
        Self { members }
    }
}

#[async_trait]
impl KeptHandler for LetGoOfDeletedAccountListener {
    const NAME: &'static str = "let-go-of-deleted-account";
    const LISTENS_TO: &'static [&'static str] = &[DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let AccountEventDTO::Deleted { .. } = told.event.body else {
            return Err("this tells no account deleted".into());
        };

        Ok(self
            .members
            .let_go_of(
                Some(transaction),
                &AccountId::from(told.aggregate.id),
                Version::of(told.aggregate.version),
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use authorizing::AllowingEverything;
    use clock::FixedClock;
    use eventsourcing::{Agent, AggregateId, EventStore, InMemoryEventStore};
    use inbox::{InMemoryInbox, Inboxed};
    use members_catalog::InMemoryMembershipCatalog;
    use members_core::{
        AccountParts, AccountPeople, InMemoryAccountPeople, InMemoryTombstones, KIND, Member,
        MembersEvent, MembershipCatalog, Person, ProjectLink, Role,
    };
    use messaging::{Listener, RoutingKey};
    use serde_json::json;
    use time::OffsetDateTime;
    use transactions::InMemoryTransactions;

    use email::EmailAddress;

    use super::*;

    use members_core::MembersStores;

    struct Bench {
        store: Arc<InMemoryEventStore<MembersEvent>>,
        catalog: Arc<InMemoryMembershipCatalog>,
        accounts: Arc<InMemoryAccountPeople>,
        members: MembersCore,
        listener: Inboxed<LetGoOfDeletedAccountListener>,
    }

    fn bench() -> Bench {
        let store = Arc::new(InMemoryEventStore::new());
        let catalog = Arc::new(InMemoryMembershipCatalog::new());
        let tombstones = InMemoryTombstones::new();
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let members = MembersCore::new(
            MembersStores {
                store: store.clone(),
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog: catalog.clone(),
                accounts: AccountParts::of(accounts.clone()),
                projects: Arc::new(members_core::InMemoryKnownProjects::new(tombstones.clone())),
                tombstones: Arc::new(tombstones),
            },
            Arc::new(AllowingEverything),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        );

        Bench {
            listener: Inboxed::new(
                LetGoOfDeletedAccountListener::new(members.clone()),
                Arc::new(InMemoryTransactions::new()),
                Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                    OffsetDateTime::UNIX_EPOCH,
                )))),
            ),
            store,
            catalog,
            accounts,
            members,
        }
    }

    fn ada() -> AccountId {
        AccountId::from("account_ada")
    }

    fn deleted(event: serde_json::Value) -> Message {
        eventpublishing::published(
            DELETED,
            "account",
            "account_ada",
            9,
            event,
            &Agent::System,
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    async fn in_project(bench: &Bench, project: &str, joining: &[(&str, Role)]) {
        bench
            .members
            .found(None, project, "account_ada")
            .await
            .expect("founding should succeed");
        for (account, role) in joining {
            bench
                .members
                .join(None, project, account, *role)
                .await
                .expect("joining should succeed");
        }
        bench
            .members
            .catalogue(None, &ProjectLink::from(project))
            .await
            .expect("cataloguing should succeed");
    }

    async fn told_since_founding(bench: &Bench, project: &str, joined: u64) -> Vec<MembersEvent> {
        bench
            .store
            .read_from(
                None,
                &AggregateId::from(&ProjectLink::from(project)),
                KIND,
                Version::of(joined + 2),
            )
            .await
            .expect("reading should succeed")
            .into_iter()
            .map(|recorded| recorded.event)
            .collect()
    }

    #[tokio::test]
    async fn a_deleted_account_is_let_go_of_every_project_and_forgotten() {
        // given: the listener
        let bench = bench();
        // expect: it hears an account deleted
        assert!(
            bench
                .listener
                .hears(&RoutingKey::parse(DELETED).expect("a declared key"))
        );
        // given: ada the only owner of one project with grace in it, and alone in another
        in_project(&bench, "project_shared", &[("account_grace", Role::Reader)]).await;
        in_project(&bench, "project_alone", &[]).await;
        // and: she is known, and leaving
        bench
            .members
            .remember_person(
                None,
                &Person {
                    account: ada(),
                    name: "Ada Lovelace".to_owned(),
                    email: EmailAddress::new("ada@example.com")
                        .expect("the address is well formed"),
                },
            )
            .await
            .expect("remembering should succeed");
        bench
            .members
            .remember_leaving(
                None,
                &ada(),
                Version::of(7),
                Some(OffsetDateTime::UNIX_EPOCH),
            )
            .await
            .expect("remembering should succeed");

        // when: her account is heard deleted, twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&deleted(json!({ "version": 9, "name": "DELETED" })))
                .await
                .expect("messages come at least once");
        }

        // then: grace owns the shared project and ada is gone from it,
        // its events collapsed so that none of them names her any more
        assert_eq!(
            told_since_founding(&bench, "project_shared", 1).await,
            vec![MembersEvent::Snapshotted {
                members: vec![Member {
                    account: AccountId::from("account_grace"),
                    role: Role::Owner,
                }],
                disbanded: false,
            }]
        );
        // and: the project she was alone in is left with nobody, its events collapsed too
        assert_eq!(
            told_since_founding(&bench, "project_alone", 0).await,
            vec![MembersEvent::Snapshotted {
                members: Vec::new(),
                disbanded: false,
            }]
        );
        // and: she is known no more, nor leaving
        assert!(
            bench
                .accounts
                .people(None, &[ada()])
                .await
                .expect("asking should succeed")
                .is_empty()
        );
        assert!(
            bench
                .catalog
                .leaving(&[ada()])
                .await
                .expect("asking should succeed")
                .is_empty()
        );
    }

    fn bo() -> AccountId {
        AccountId::from("account_bo")
    }

    #[tokio::test]
    async fn an_account_deleted_before_it_joins_is_not_let_in() {
        // given: ada's project, and bo's account heard deleted
        let bench = bench();
        in_project(&bench, "project_shared", &[]).await;
        bench
            .members
            .let_go_of(None, &bo(), Version::of(3))
            .await
            .expect("letting go should succeed");

        // when: his acceptance of an invitation into it is heard late
        bench
            .members
            .join(None, "project_shared", "account_bo", Role::Reader)
            .await
            .expect("joining should succeed");

        // then: nobody joined
        assert!(
            told_since_founding(&bench, "project_shared", 0)
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_member_not_listed_yet_when_their_account_is_deleted_is_let_go_once_listed() {
        // given: ada's project, and bo joined it, not listed yet
        let bench = bench();
        in_project(&bench, "project_shared", &[]).await;
        bench
            .members
            .join(None, "project_shared", "account_bo", Role::Reader)
            .await
            .expect("joining should succeed");
        // and: his account heard deleted before he is listed
        bench
            .members
            .let_go_of(None, &bo(), Version::of(3))
            .await
            .expect("letting go should succeed");

        // when: the project's members are listed
        bench
            .members
            .catalogue(None, &ProjectLink::from("project_shared"))
            .await
            .expect("cataloguing should succeed");

        // then: he is let go of it, its events collapsed so that none of them names him, and listed nowhere
        assert_eq!(
            told_since_founding(&bench, "project_shared", 1).await,
            vec![MembersEvent::Snapshotted {
                members: vec![Member {
                    account: ada(),
                    role: Role::Owner,
                }],
                disbanded: false,
            }]
        );
        assert!(
            bench
                .catalog
                .memberships_of(None, &bo())
                .await
                .expect("asking should succeed")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn what_tells_no_deletion_is_refused() {
        // given: the listener
        let bench = bench();

        // expect: hearing what is no deletion fails
        assert!(
            bench
                .listener
                .handle(&deleted(json!({ "version": 9, "name": "EMAIL_VERIFIED" })))
                .await
                .is_err(),
            "a message the listener cannot act on belongs among the refusals"
        );
    }
}
