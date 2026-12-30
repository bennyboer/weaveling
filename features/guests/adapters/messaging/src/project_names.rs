use eventsourcing::Version;
use guests_core::GuestsCore;
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::{
    DELETED, ProjectEventDTO, ProjectRestatedDTO, RENAMED, RESTATED, RestatedStandingDTO, STARTED,
};
use projects_support::{CopyRebuilders, HearsProjects, ProjectCopy};
use transactions::Transaction;

/// The guests' copy of the names projects go by, rebuilt by the projects telling every project again.
pub const PROJECT_NAMES: ProjectCopy = ProjectCopy::new(
    "guest-project-names",
    &[<RememberProjectNamesListener as KeptHandler>::NAME],
    0,
    CopyRebuilders {
        chore: "rebuild-guests-lists",
        start: "start-guests-rebuilds",
        finish: "finish-guests-rebuilds",
    },
);

/// Hears the names projects go by, so an account finds what was shared with it by the name of the work;
/// once a project is deleted, its name is forgotten.
pub struct RememberProjectNamesListener {
    guests: GuestsCore,
}

impl RememberProjectNamesListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberProjectNamesListener {
    const NAME: &'static str = "guests-remember-project-names";
    const LISTENS_TO: &'static [&'static str] = &[STARTED, RENAMED, DELETED, RESTATED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        if message.routing.to_string() == RESTATED {
            return self.take_in_restated(transaction, message).await;
        }
        let told = eventpublishing::published_in::<ProjectEventDTO>(message)?;
        let project = told.aggregate.id.as_str();

        match told.event.body {
            ProjectEventDTO::Started { name } | ProjectEventDTO::Renamed { name } => Ok(self
                .guests
                .remember_project_name(
                    Some(transaction),
                    project,
                    &name,
                    Version::of(told.aggregate.version),
                )
                .await?),
            ProjectEventDTO::Deleted => Ok(self
                .guests
                .forget_project(Some(transaction), project, message.occurred_at)
                .await?),
            _ => Err("this tells neither a project's name nor that it was deleted".into()),
        }
    }
}

impl RememberProjectNamesListener {
    /// Keeps the name of a project told again, or forgets a project told again as deleted.
    async fn take_in_restated(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told: ProjectRestatedDTO = message.payload_as()?;

        match told.standing {
            RestatedStandingDTO::Kept { name, .. } => Ok(self
                .guests
                .remember_project_name(
                    Some(transaction),
                    &told.id,
                    &name,
                    Version::of(told.version),
                )
                .await?),
            RestatedStandingDTO::Deleted => Ok(self
                .guests
                .forget_project(Some(transaction), &told.id, message.occurred_at)
                .await?),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{AccessAuthorizer, InMemoryAccess};
    use accounts_support::InMemoryAccountPeople;
    use clock::FixedClock;
    use email::AddressKey;
    use eventsourcing::InMemoryEventStore;
    use guests_catalog::{
        InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
    };
    use inbox::{InMemoryInbox, Inboxed};
    use limits::InMemoryThrottles;
    use messaging::{Listener, RoutingKey};
    use projects_support::{InMemoryKnownProjects, ProjectNames};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use transactions::InMemoryTransactions;

    use tombstones::InMemoryTombstones;

    use super::*;

    use guests_core::{
        AccountParts, Guards, GuestStores, ProjectParts, ReadingCopyParts, Remembered,
    };
    use readings_support::InMemoryKnownReadingCopies;

    fn told(key: &str, body: Value, version: u64) -> Message {
        Message::opening(
            RoutingKey::parse(key).expect("a declared key"),
            json!({
                "event": body,
                "aggregate": { "id": "project_loom", "kind": "project", "version": version },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": {},
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn restated(body: Value) -> Message {
        Message::opening(
            RoutingKey::parse(RESTATED).expect("a declared key"),
            body,
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn the_name_of_a_project_is_kept_as_it_is_started_and_renamed_and_forgotten_once_it_is_deleted()
     {
        // given: the listener remembering project names
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let tombstones = InMemoryTombstones::new();
        let transactions = Arc::new(InMemoryTransactions::new());
        let names = Arc::new(InMemoryKnownProjects::new(tombstones.clone()));
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new()));
        let listener = Inboxed::new(
            RememberProjectNamesListener::new(GuestsCore::new(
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
                    accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                        tombstones.clone(),
                    ))),
                    projects: ProjectParts::of(names.clone()),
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
        let name_of_the_loom = || async {
            names
                .name_of(None, "project_loom")
                .await
                .expect("the list answers")
        };

        // when: the loom is started, then renamed
        listener
            .handle(&told(
                STARTED,
                json!({ "version": 0, "name": "STARTED", "project_name": "The Loom" }),
                1,
            ))
            .await
            .expect("hearing a project started should succeed");
        listener
            .handle(&told(
                RENAMED,
                json!({ "version": 0, "name": "RENAMED", "project_name": "The Great Loom" }),
                2,
            ))
            .await
            .expect("hearing a project renamed should succeed");

        // then: it goes by its new name
        assert_eq!(name_of_the_loom().await.as_deref(), Some("The Great Loom"));

        // when: it is deleted
        listener
            .handle(&told(
                DELETED,
                json!({ "version": 0, "name": "DELETED" }),
                3,
            ))
            .await
            .expect("hearing a project deleted should succeed");

        // then: its name is forgotten
        assert_eq!(name_of_the_loom().await, None);
        // and: a project told again is kept by its name, or forgotten once told deleted
        listener
            .handle(&restated(
                json!({ "id": "project_shed", "version": 4, "standing": "kept", "name": "The Shed", "in_the_trash": true }),
            ))
            .await
            .expect("hearing a project told again should succeed");
        assert_eq!(
            names
                .name_of(None, "project_shed")
                .await
                .expect("the list answers")
                .as_deref(),
            Some("The Shed")
        );
        listener
            .handle(&restated(
                json!({ "id": "project_shed", "version": 5, "standing": "deleted" }),
            ))
            .await
            .expect("hearing a project told again should succeed");
        assert_eq!(
            names
                .name_of(None, "project_shed")
                .await
                .expect("the list answers"),
            None
        );
        // and: nothing else of a project is heard
        assert!(
            !listener
                .hears(&RoutingKey::parse(projects_contract::TRASHED).expect("a declared key"))
        );
    }
}
