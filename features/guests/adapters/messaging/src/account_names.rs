use accounts_contract::{AccountEventDTO, DELETED, SIGNED_UP, SIGNED_UP_BY_INVITATION};
use accounts_support::HearsAccountNames;
use eventsourcing::AccountId;
use guests_core::GuestsCore;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transactions::Transaction;

/// Hears the names accounts sign up with, so whoever follows a link is told who shares it;
/// once an account is deleted, its name is forgotten, and so is every guest it joined as.
pub struct RememberAccountNamesListener {
    guests: GuestsCore,
}

impl RememberAccountNamesListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberAccountNamesListener {
    const NAME: &'static str = "guests-remember-account-names";
    const LISTENS_TO: &'static [&'static str] = &[SIGNED_UP, SIGNED_UP_BY_INVITATION, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<AccountEventDTO>(message)?;
        let account = AccountId::from(told.aggregate.id);

        match told.event.body {
            AccountEventDTO::SignedUp { personal }
            | AccountEventDTO::SignedUpByInvitation { personal } => Ok(self
                .guests
                .remember_account_name(Some(transaction), &account, &personal.name)
                .await?),
            AccountEventDTO::Deleted { .. } => {
                self.guests
                    .forget_account_name(Some(&mut *transaction), &account, message.occurred_at)
                    .await?;

                Ok(self
                    .guests
                    .forget_guests_joined_as(transaction, &account)
                    .await?)
            }
            _ => Err("this tells neither a sign-up nor an account deleted".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{AccessAuthorizer, InMemoryAccess};
    use accounts_support::{AccountNames, InMemoryAccountPeople};
    use clock::FixedClock;
    use email::AddressKey;
    use eventsourcing::InMemoryEventStore;
    use guests_catalog::{
        InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
    };
    use inbox::{InMemoryInbox, Inboxed};
    use limits::InMemoryThrottles;
    use messaging::{Listener, RoutingKey};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use transactions::InMemoryTransactions;

    use tombstones::InMemoryTombstones;

    use super::*;

    use guests_core::{
        AccountParts, Guards, GuestStores, ProjectParts, ReadingCopyParts, Remembered,
    };
    use projects_support::InMemoryKnownProjects;
    use readings_support::InMemoryKnownReadingCopies;

    fn told(key: &str, body: Value, version: u64) -> Message {
        Message::opening(
            RoutingKey::parse(key).expect("a declared key"),
            json!({
                "event": body,
                "aggregate": { "id": "account_ada", "kind": "account", "version": version },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": {},
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn the_name_of_an_account_is_kept_once_it_signs_up_and_forgotten_once_it_is_deleted() {
        // given: the listener remembering account names
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let tombstones = InMemoryTombstones::new();
        let transactions = Arc::new(InMemoryTransactions::new());
        let names = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new()));
        let listener = Inboxed::new(
            RememberAccountNamesListener::new(GuestsCore::new(
                GuestStores {
                    invitation_store: Arc::new(InMemoryEventStore::new()),
                    guest_store: Arc::new(InMemoryEventStore::new()),
                    known_project_guest_store: Arc::new(InMemoryEventStore::new()),
                    invitations: Arc::new(InMemoryGuestInvitationCatalog::new(tombstones.clone())),
                    guests: Arc::new(InMemoryGuestCatalog::new(tombstones.clone())),
                    known_project_guests: Arc::new(
                        guests_catalog::InMemoryKnownProjectGuestCatalog::new(tombstones.clone()),
                    ),
                    pending: Arc::new(guests_catalog::InMemoryPendingGuestInvitations::new()),
                    sessions: Arc::new(InMemoryGuestSessions::new()),
                    tombstones: Arc::new(tombstones.clone()),
                    transactions: transactions.clone(),
                },
                Remembered {
                    accounts: AccountParts::of(names.clone()),
                    projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                        tombstones.clone(),
                    ))),
                    reading_copies: ReadingCopyParts::of(Arc::new(
                        InMemoryKnownReadingCopies::new(tombstones.clone()),
                    )),
                    access: access.clone(),
                    blocks: Arc::new(guests_catalog::InMemoryKnownBlocks::new(tombstones.clone())),
                },
                Guards {
                    authorizer: Arc::new(access),
                    throttles: Arc::new(InMemoryThrottles::default()),
                    address_key: AddressKey::drawn(),
                },
                clock.clone(),
            )),
            transactions,
            Arc::new(InMemoryInbox::new(clock)),
        );
        let ada = AccountId::from("account_ada");

        // when: ada signs up
        listener
            .handle(&told(
                SIGNED_UP,
                json!({ "version": 0, "name": "SIGNED_UP", "personal": { "name": "Ada Lovelace", "email": "ada@example.org" } }),
                1,
            ))
            .await
            .expect("hearing a sign-up should succeed");

        // then: her name is kept
        assert_eq!(
            names
                .name_of(&ada)
                .await
                .expect("the list answers")
                .as_deref(),
            Some("Ada Lovelace")
        );

        // when: her account is deleted
        listener
            .handle(&told(
                DELETED,
                json!({ "version": 0, "name": "DELETED" }),
                2,
            ))
            .await
            .expect("hearing an account deleted should succeed");

        // then: her name is forgotten
        assert_eq!(names.name_of(&ada).await.expect("the list answers"), None);
        // and: nothing else of an account is heard
        assert!(
            !listener.hears(
                &RoutingKey::parse(accounts_contract::EMAIL_VERIFIED).expect("a declared key")
            )
        );
    }
}
