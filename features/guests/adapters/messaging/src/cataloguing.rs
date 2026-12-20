use async_trait::async_trait;
use guests_contract::{
    ACCESS_TOKEN_RENEWED, DELETED, GUEST_JOINED, GuestEventDTO, GuestInvitationEventDTO, ISSUED,
    JOINED, KnownProjectGuestEventDTO, LET_BACK_IN, RENAMED, SHUT_OUT, SHUT_OUT_SETTLED, WITHDRAWN,
    known_project_guest,
};
use guests_core::{GuestId, GuestInvitationId, GuestsCore, KnownProjectGuestId};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps each invitation in the list of the invitations to its subject, read back as it stands,
/// apart from the transaction it changed in.
pub struct CatalogueGuestInvitationListener {
    guests: GuestsCore,
}

impl CatalogueGuestInvitationListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for CatalogueGuestInvitationListener {
    const NAME: &'static str = "catalogue-guest-invitation";
    const LISTENS_TO: &'static [&'static str] = &[ISSUED, GUEST_JOINED, WITHDRAWN, DELETED];
    const WHEN_REFUSED: &'static str = "An invitation for guests was issued, joined or withdrawn, but the list of a copy's invitations does not show it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        let invitation: GuestInvitationId = told
            .aggregate
            .id
            .parse()
            .map_err(|_| "the message names no invitation")?;

        Ok(self
            .guests
            .catalogue(Some(transaction), &invitation)
            .await?)
    }
}

/// Keeps each guest in the list of the guests who joined, read back as they stand,
/// so they are found by their access token when they come back.
pub struct CatalogueGuestListener {
    guests: GuestsCore,
}

impl CatalogueGuestListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for CatalogueGuestListener {
    const NAME: &'static str = "catalogue-guest";
    const LISTENS_TO: &'static [&'static str] = &[
        JOINED,
        ACCESS_TOKEN_RENEWED,
        RENAMED,
        SHUT_OUT,
        LET_BACK_IN,
        SHUT_OUT_SETTLED,
    ];
    const WHEN_REFUSED: &'static str = "A guest joined, their own link was sent again, they were renamed, shut out or let back in, but the list of the guests who joined does not show it. They may not get in through their own link, the old one may still let them in, they are listed under the name before, or listed as let in or shut out when they no longer are.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest: GuestId = told
            .aggregate
            .id
            .parse()
            .map_err(|_| "the message names no guest")?;

        Ok(self
            .guests
            .catalogue_guest(Some(transaction), &guest)
            .await?)
    }
}

/// Keeps each known guest in the list of whom their project knows, read back as they stand,
/// so the owners and authors find whom they may invite again.
pub struct CatalogueKnownProjectGuestListener {
    guests: GuestsCore,
}

impl CatalogueKnownProjectGuestListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl KeptHandler for CatalogueKnownProjectGuestListener {
    const NAME: &'static str = "catalogue-known-project-guest";
    const LISTENS_TO: &'static [&'static str] = &[
        known_project_guest::JOINED,
        known_project_guest::CONSENT_GIVEN,
        known_project_guest::CONSENT_WITHDRAWN,
        known_project_guest::CONTACTED,
        known_project_guest::RENAMED,
        known_project_guest::LEFT,
        known_project_guest::FORGOTTEN,
    ];
    const WHEN_REFUSED: &'static str = "Someone a project knows as its guest joined, consented, was contacted or renamed, left or was forgotten, but the list of the project's known guests does not show it. They may be listed under an old name, in the wrong order, or forgotten too early or too late.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<KnownProjectGuestEventDTO>(message)?;
        let known: KnownProjectGuestId = told
            .aggregate
            .id
            .parse()
            .map_err(|_| "the message names no known guest")?;

        Ok(self
            .guests
            .catalogue_known_project_guest(Some(transaction), &known)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{InMemoryAccess, KeptAccess};
    use accounts_support::InMemoryAccountNames;
    use clock::FixedClock;
    use email::{AddressKey, EmailAddress};
    use eventsourcing::{Agent, AggregateId, EventSourcingService, InMemoryEventStore};
    use guests_catalog::{
        InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
        InMemoryProjectNameCatalog, InMemorySubjectCatalog,
    };
    use guests_core::{
        AccessToken, Guest, GuestCatalog, GuestCommand, GuestEvent, GuestName, Joiner, Joining,
        ProjectLink, Purpose, ReadingCopyLink, Subject, Through,
    };
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use serde_json::json;
    use throttling::InMemoryThrottles;
    use time::OffsetDateTime;
    use transacting::{InMemoryTransactions, Transactions};

    use super::*;

    use guests_core::{Guards, GuestStores, Remembered};

    #[tokio::test]
    async fn a_guest_who_joined_is_listed_and_found_by_their_access_token() {
        // given: the listener keeping the list of guests, and priya, who joined
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let guest_store = Arc::new(InMemoryEventStore::<GuestEvent>::new());
        let listed = Arc::new(InMemoryGuestCatalog::new());
        let access = KeptAccess::new(Arc::new(InMemoryAccess::new()));
        let listener = Inboxed::new(
            CatalogueGuestListener::new(GuestsCore::new(
                GuestStores {
                    invitation_store: Arc::new(InMemoryEventStore::new()),
                    guest_store: guest_store.clone(),
                    known_project_guest_store: Arc::new(InMemoryEventStore::new()),
                    invitations: Arc::new(InMemoryGuestInvitationCatalog::new()),
                    subjects: Arc::new(InMemorySubjectCatalog::new()),
                    guests: listed.clone(),
                    known_project_guests: Arc::new(
                        guests_catalog::InMemoryKnownProjectGuestCatalog::new(),
                    ),
                    pending: Arc::new(guests_catalog::InMemoryPendingGuestInvitations::new()),
                    sessions: Arc::new(InMemoryGuestSessions::new()),
                    transactions: transactions.clone(),
                },
                Remembered {
                    names: Arc::new(InMemoryAccountNames::new()),
                    project_names: Arc::new(InMemoryProjectNameCatalog::new()),
                    access: access.clone(),
                    kept_blocks: Arc::new(guests_catalog::InMemoryKeptBlocks::new()),
                },
                Guards {
                    authorizer: Arc::new(access),
                    throttles: Arc::new(InMemoryThrottles::default()),
                    address_key: AddressKey::drawn(),
                },
                clock.clone(),
            )),
            transactions.clone(),
            Arc::new(InMemoryInbox::new(clock.clone())),
        );
        let priya = GuestId::generate(OffsetDateTime::UNIX_EPOCH);
        let token = AccessToken::given("priyas-access-token");
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        let guests = EventSourcingService::<Guest>::new(guest_store, clock);
        guests
            .begin(
                &mut transaction,
                &AggregateId::from(&priya),
                GuestCommand::Join(Joining {
                    invitation: GuestInvitationId::generate(OffsetDateTime::UNIX_EPOCH),
                    subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                    project: ProjectLink::from("project_loom"),
                    through: Through::Purpose(
                        Purpose::new("Writing group").expect("a purpose is fine"),
                    ),
                    who: Joiner::Named {
                        name: GuestName::new("Priya").expect("a name is fine"),
                        email: Some(
                            EmailAddress::new("priya@example.org").expect("an address is fine"),
                        ),
                        access_token: token.digest(),
                    },
                    language: None,
                }),
                &Agent::System,
            )
            .await
            .expect("joining should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        // when: her joining is heard
        listener
            .handle(&Message::opening(
                RoutingKey::parse(JOINED).expect("a declared key"),
                json!({
                    "event": { "version": 0, "name": "JOINED", "invitation": "guest_invitation_1", "subject": "reading_copy:copy_loom", "guest_name": "Priya" },
                    "aggregate": { "id": priya.to_string(), "kind": "guest", "version": 1 },
                    "agent": { "kind": "system" },
                    "occurred_at": "1970-01-01T00:00:00Z",
                    "context": { "project": "project_loom" },
                }),
                OffsetDateTime::UNIX_EPOCH,
            ))
            .await
            .expect("hearing a guest joined should succeed");

        // then: she is listed, found by her access token
        let found = listed
            .with_access_token(&token.digest())
            .await
            .expect("the list answers")
            .expect("priya is listed");
        assert_eq!(found.id, priya);
        assert_eq!(found.who.name().map(GuestName::as_str), Some("Priya"));

        // when: she goes by another name, and that is heard
        let mut transaction = transactions
            .begin()
            .await
            .expect("beginning should succeed");
        guests
            .execute(
                &mut transaction,
                &AggregateId::from(&priya),
                GuestCommand::Rename(GuestName::new("Priya R.").expect("a name is fine")),
                &Agent::System,
            )
            .await
            .expect("renaming should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
        listener
            .handle(&Message::opening(
                RoutingKey::parse(RENAMED).expect("a declared key"),
                json!({
                    "event": { "version": 1, "name": "RENAMED", "guest_name": "Priya R." },
                    "aggregate": { "id": priya.to_string(), "kind": "guest", "version": 2 },
                    "agent": { "kind": "system" },
                    "occurred_at": "1970-01-01T00:00:00Z",
                    "context": { "project": "project_loom" },
                }),
                OffsetDateTime::UNIX_EPOCH,
            ))
            .await
            .expect("hearing a guest renamed should succeed");

        // then: she is listed under it
        let found = listed
            .with_access_token(&token.digest())
            .await
            .expect("the list answers")
            .expect("priya is listed");
        assert_eq!(found.who.name().map(GuestName::as_str), Some("Priya R."));
    }
}
