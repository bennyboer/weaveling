use accounts_contract::{AccountEventDTO, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use inbox::KeptHandler;
use members_core::{MembersCore, Person};
use messaging::{Failure, Message};
use transactions::Transaction;

pub struct RememberWhoSignedUpListener {
    members: MembersCore,
}

impl RememberWhoSignedUpListener {
    pub fn new(members: MembersCore) -> Self {
        Self { members }
    }
}

#[async_trait]
impl KeptHandler for RememberWhoSignedUpListener {
    const NAME: &'static str = "remember-who-signed-up";
    const LISTENS_TO: &'static [&'static str] = &[SIGNED_UP, SIGNED_UP_BY_INVITATION];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let (AccountEventDTO::SignedUp { personal }
        | AccountEventDTO::SignedUpByInvitation { personal }) = told.event.body
        else {
            return Err("this is no sign-up".into());
        };

        Ok(self
            .members
            .remember_person(
                Some(transaction),
                &Person {
                    account: AccountId::from(told.aggregate.id),
                    name: personal.name,
                    email: EmailAddress::new(&personal.email)?,
                },
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use authorizing::AllowingEverything;
    use clock::FixedClock;
    use eventsourcing::{AccountId, Agent, InMemoryEventStore};
    use members_catalog::InMemoryMembershipCatalog;
    use messaging::{Listener, RoutingKey};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use transactions::InMemoryTransactions;

    use inbox::{InMemoryInbox, Inboxed};

    use super::*;

    use members_core::{
        AccountParts, AccountPeople, InMemoryAccountPeople, InMemoryTombstones, MembersStores,
    };

    struct Bench {
        accounts: Arc<InMemoryAccountPeople>,
        listener: Inboxed<RememberWhoSignedUpListener>,
    }

    fn bench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let accounts = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let members = MembersCore::new(
            MembersStores {
                store: Arc::new(InMemoryEventStore::new()),
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog: Arc::new(InMemoryMembershipCatalog::new()),
                accounts: AccountParts::of(accounts.clone()),
                projects: Arc::new(members_core::InMemoryKnownProjects::new(tombstones.clone())),
                tombstones: Arc::new(tombstones),
            },
            Arc::new(AllowingEverything),
            Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        );

        Bench {
            accounts,
            listener: Inboxed::new(
                RememberWhoSignedUpListener::new(members),
                Arc::new(InMemoryTransactions::new()),
                Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
                    OffsetDateTime::UNIX_EPOCH,
                )))),
            ),
        }
    }

    fn told(routing: &str, event: Value) -> Message {
        eventpublishing::published(
            routing,
            "account",
            "account_ada",
            1,
            event,
            &Agent::Account(AccountId::from("account_ada")),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn ada_signed_up(named: &str) -> Value {
        json!({
            "version": 1,
            "name": named,
            "personal": { "name": "Ada Lovelace", "email": "ada@example.com" },
        })
    }

    async fn known(bench: &Bench) -> Vec<Person> {
        bench
            .accounts
            .people(None, &[AccountId::from("account_ada")])
            .await
            .expect("asking should succeed")
    }

    #[tokio::test]
    async fn whoever_signed_up_either_way_is_known_by_name_and_address() {
        for (routing, named) in [
            (SIGNED_UP, "SIGNED_UP"),
            (SIGNED_UP_BY_INVITATION, "SIGNED_UP_BY_INVITATION"),
        ] {
            // given: the listener
            let bench = bench();
            // expect: it hears each way of signing up
            assert!(
                bench
                    .listener
                    .hears(&RoutingKey::parse(routing).expect("a declared key"))
            );

            // when: a sign-up is heard
            bench
                .listener
                .handle(&told(routing, ada_signed_up(named)))
                .await
                .expect("a sign-up is taken in");

            // then: whoever signed up is known by name and address
            assert_eq!(
                known(&bench).await,
                vec![Person {
                    account: AccountId::from("account_ada"),
                    name: "Ada Lovelace".to_owned(),
                    email: EmailAddress::new("ada@example.com")
                        .expect("the address is well formed"),
                }]
            );
        }
    }

    #[tokio::test]
    async fn what_is_no_sign_up_is_refused_and_teaches_nothing() {
        // given: the listener
        let bench = bench();

        // expect: hearing what is no sign-up fails
        for unreadable in [
            told(SIGNED_UP, json!({ "version": 1, "name": "EMAIL_VERIFIED" })),
            told(SIGNED_UP, json!({ "version": 1, "name": "SIGNED_UP" })),
        ] {
            assert!(
                bench.listener.handle(&unreadable).await.is_err(),
                "a message the listener cannot act on belongs among the refusals"
            );
        }
        // and: nobody is known
        assert!(known(&bench).await.is_empty());
    }
}
