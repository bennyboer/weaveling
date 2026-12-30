use std::sync::{Arc, Mutex};

use access::{AccessAuthorizer, InMemoryAccess};
use accounts_support::{HearsAccountNames, InMemoryAccountPeople};
use admission::Routes;
use async_trait::async_trait;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum_test::{TestResponse, TestServer};
use chores::{Chore, InMemoryChoreLeases};
use clock::{Clock, FixedClock};
use email::{AddressDigest, EmailAddress};
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, InMemoryEventStore, Version};
use guests_catalog::{InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions};
use guests_contract::{
    FORGOTTEN, ForWhomDTO, GUEST_SESSION_COOKIE, GuestEventDTO, GuestInvitationDTO,
    GuestInvitationEventDTO, INVITING_AGAIN_PREVENTED, InvitedToRequest, IssuedInvitationResponse,
    MakeGuestInvitationsRequest, SubjectDTO,
};
use guests_core::{
    AccountParts, GuestInvitationEvent, GuestsCore, KIND, ProjectParts, ReadingCopyParts, SharedAs,
};
use inbox::InMemoryInbox;
use limits::{InMemoryThrottles, RateLimit};
use mailing::FakeMailbox;
use members_contract::{FOUNDED, JOINED, role};
use messaging::{
    DeliveryConsumer, Failure, Handler, InMemoryDeliveries, InProcessDispatcher, Listener, Message,
    WithoutInbox,
};
use outbox::{InMemoryOutbox, Outbox};
use projects_support::InMemoryKnownProjects;
use readings_support::{HearsReadingCopies, InMemoryKnownReadingCopies};
use rebuilds_support::InMemoryRebuildRuns;
use serde_json::{Value, json};
use speech::Language;
use time::{Duration, OffsetDateTime};
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;
use wiring::{Context, Heard, Messaging, Secrets};

/// When the tests' clock stands.
pub const NOW: i64 = 1_700_000_000;

/// Where the tests' instance is served, as its configuration tells it.
pub const SERVED_AT: &str = "https://weaveling.example.com";

/// The chore the feature rebuilds its lists and copies with.
const REBUILDING: &str = "rebuild-guests-lists";

/// The guests feature wired as it runs, its messages delivered to its own listeners once a test lets them settle.
pub struct Guests {
    pub core: GuestsCore,
    pub clock: Arc<FixedClock>,
    /// What was mailed, as the instance's mailer would have sent it.
    pub mailbox: Arc<FakeMailbox>,
    /// The known guests of each project, as they are listed.
    pub known: Arc<guests_catalog::InMemoryKnownProjectGuestCatalog>,
    /// The invitations to each subject, as they are listed.
    pub invitations: Arc<InMemoryGuestInvitationCatalog>,
    /// The guests who joined, as they are listed.
    pub who_joined: Arc<InMemoryGuestCatalog>,
    /// Where the rebuilds of its lists and copies stand.
    pub rebuilds: Arc<InMemoryRebuildRuns>,
    /// The chore that carries out the rebuilds of its lists and copies.
    pub rebuilding: Arc<dyn Chore>,
    routes: Routes,
    outbox: Arc<InMemoryOutbox>,
    consuming: DeliveryConsumer,
    invitation_events: Arc<InMemoryEventStore<GuestInvitationEvent>>,
    secrets: Secrets,
    prevented: Arc<HeardInvitingAgainPrevented>,
    forgotten: Arc<HeardGuestsForgotten>,
    listeners: Vec<Arc<dyn Listener>>,
}

/// Hears each guest forgotten, as it went out, by whether their comments are to be deleted too.
#[derive(Default)]
struct HeardGuestsForgotten {
    heard: Mutex<Vec<bool>>,
}

#[async_trait]
impl Handler for HeardGuestsForgotten {
    const NAME: &'static str = "tests-hear-guests-forgotten";
    const LISTENS_TO: &'static [&'static str] = &[FORGOTTEN];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Fleeting;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let GuestEventDTO::Forgotten { delete_comments } = told.event.body else {
            return Err("this tells of no guest forgotten".into());
        };
        self.heard
            .lock()
            .expect("what was heard is never poisoned")
            .push(delete_comments);

        Ok(())
    }
}

/// Hears each inviting again prevented, as it went out.
#[derive(Default)]
struct HeardInvitingAgainPrevented {
    heard: Mutex<Vec<GuestInvitationEventDTO>>,
}

#[async_trait]
impl Handler for HeardInvitingAgainPrevented {
    const NAME: &'static str = "tests-hear-inviting-again-prevented";
    const LISTENS_TO: &'static [&'static str] = &[INVITING_AGAIN_PREVENTED];
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Fleeting;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        self.heard
            .lock()
            .expect("what was heard is never poisoned")
            .push(told.event.body);

        Ok(())
    }
}

impl Guests {
    /// Each guest forgotten, as it went out, by whether their comments are to be deleted too.
    pub fn forgotten_deleting_comments(&self) -> Vec<bool> {
        self.forgotten
            .heard
            .lock()
            .expect("what was heard is never poisoned")
            .clone()
    }

    /// Each inviting again told prevented, as it went out.
    pub fn prevented_from_inviting_again(&self) -> Vec<GuestInvitationEventDTO> {
        self.prevented
            .heard
            .lock()
            .expect("what was heard is never poisoned")
            .clone()
    }

    /// The digest of an address, as the instance's address key draws it.
    pub fn digest_of(&self, address: &str) -> String {
        AddressDigest::of(
            &EmailAddress::new(address).expect("an address is fine"),
            &self.secrets.address_key,
        )
        .as_str()
        .to_owned()
    }

    /// Its routes, as an account calls them.
    pub fn as_(&self, account: &str) -> TestServer {
        TestServer::new(
            self.routes
                .clone()
                .served_as(Agent::Account(AccountId::from(account))),
        )
    }

    /// Its routes open to anyone, as someone signed out calls them.
    pub fn anyone(&self) -> TestServer {
        TestServer::new(guests_rest::recognising(
            self.core.clone(),
            self.routes.clone(),
        ))
    }

    /// What an invitation shared each time it was shared: as issued, then as it was shared again, if it was.
    pub async fn shared_as(&self, invitation: &str) -> Vec<SharedAs> {
        self.invitation_events
            .read_from(
                None,
                &AggregateId::from(invitation.to_owned()),
                KIND,
                Version::of(1),
            )
            .await
            .expect("reading should succeed")
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                GuestInvitationEvent::Issued(issued)
                | GuestInvitationEvent::SharedAgain(issued) => Some(issued.shared_as),
                _ => None,
            })
            .collect()
    }

    /// The languages an invitation was mailed in: as it was issued, then each time it was shared again.
    pub async fn languages_told(&self, invitation: &str) -> Vec<Option<Language>> {
        self.invitation_events
            .read_from(
                None,
                &AggregateId::from(invitation.to_owned()),
                KIND,
                Version::of(1),
            )
            .await
            .expect("reading should succeed")
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                GuestInvitationEvent::Issued(issued)
                | GuestInvitationEvent::SharedAgain(issued) => Some(issued.language),
                _ => None,
            })
            .collect()
    }

    /// The token a mail forgets whoever an invitation made for an address was meant for with, as it was issued.
    pub async fn forget_token_of(&self, invitation: &str) -> String {
        self.invitation_events
            .read_from(
                None,
                &AggregateId::from(invitation.to_owned()),
                KIND,
                Version::of(1),
            )
            .await
            .expect("reading should succeed")
            .into_iter()
            .find_map(|recorded| match recorded.event {
                GuestInvitationEvent::Issued(issued) => issued.forget_token,
                _ => None,
            })
            .expect("an invitation made for an address has a token to forget with")
            .written()
    }

    /// The listener the feature is wired with under the name.
    pub fn listener(&self, named: &str) -> &Arc<dyn Listener> {
        self.listeners
            .iter()
            .find(|listener| listener.named().as_str() == named)
            .expect("the feature should wire a listener of that name")
    }

    /// Hands a message from another feature to every listener that hears it, and settles what follows.
    pub async fn told(&self, message: Message) {
        for listener in &self.listeners {
            if listener.hears(&message.routing) {
                listener
                    .handle(&message)
                    .await
                    .expect("the listener should take this message");
            }
        }
        self.settle().await;
    }

    /// Delivers what was published, and what that leads to, until nothing is left, as the list is kept by a listener.
    pub async fn settle(&self) {
        loop {
            let published = self
                .outbox
                .deliver(128)
                .await
                .expect("delivering should succeed")
                .published;
            let taken = self.consuming.drain(128).await;

            if published == 0 && taken == 0 {
                break;
            }
        }
    }
}

/// The guests feature at `NOW`, having heard from the members that ada owns the loom project, otto writes it and bea reads it,
/// and that ada owns the shuttle project too; and of three copies: the loom, open, the closed one of the loom project,
/// closed an hour before `NOW`, and the shuttle, of the shuttle project.
pub async fn guests() -> Guests {
    assembled(Some(guests_core::GUEST_LINKS_ALLOWED.most)).await
}

/// The guests feature as `guests` has it, on an instance that mails nobody.
pub async fn guests_mailing_nobody() -> Guests {
    assembled(None).await
}

/// The guests feature as `guests` has it, on an instance that mails guests at most so many own links each hour.
pub async fn guests_mailing_at_most(each_hour: u32) -> Guests {
    assembled(Some(each_hour)).await
}

async fn assembled(mails_each_hour: Option<u32>) -> Guests {
    let clock = Arc::new(FixedClock::new(clock::at(NOW)));
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let mailbox = Arc::new(FakeMailbox::default());
    let throttles = Arc::new(InMemoryThrottles::default());
    let invitation_events = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        guests_messaging::message_for,
    ));
    let tombstones = InMemoryTombstones::new();
    let known = Arc::new(guests_catalog::InMemoryKnownProjectGuestCatalog::new(
        tombstones.clone(),
    ));
    let invitations = Arc::new(InMemoryGuestInvitationCatalog::new(tombstones.clone()));
    let who_joined = Arc::new(InMemoryGuestCatalog::new(tombstones.clone()));
    let rebuilds = Arc::new(InMemoryRebuildRuns::new());
    let ports = guests_wiring::Ports {
        chore_leases: Arc::new(InMemoryChoreLeases::new()),
        invitations: invitations.clone(),
        accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
        projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
        reading_copies: ReadingCopyParts::of(Arc::new(InMemoryKnownReadingCopies::new(
            tombstones.clone(),
        ))),
        guests: who_joined.clone(),
        known_project_guests: known.clone(),
        sessions: Arc::new(InMemoryGuestSessions::new()),
        invitation_events: invitation_events.clone(),
        guest_events: Arc::new(InMemoryEventStore::enqueuing_to(
            outbox.clone(),
            guests_messaging::guest_message_for,
        )),
        known_project_guest_events: Arc::new(InMemoryEventStore::enqueuing_to(
            outbox.clone(),
            guests_messaging::known_project_guest_message_for,
        )),
        throttles: throttles.clone(),
        blocks: Arc::new(guests_catalog::InMemoryKnownBlocks::new(tombstones.clone())),
        pending: Arc::new(guests_catalog::InMemoryPendingGuestInvitations::new()),
        tombstones: Arc::new(tombstones),
        mailing: mails_each_hour.map(|each_hour| {
            guests_wiring::mailing(
                mailbox.clone(),
                SERVED_AT,
                RateLimit::hourly(each_hour),
                throttles.clone(),
            )
        }),
        inviting: guests_core::INVITING_GUESTS_ALLOWED,
        tries: guests_core::GUEST_TRIES,
        transactions: Arc::new(InMemoryTransactions::new()),
        heard: Heard {
            access: AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
            inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        },
        outbox: outbox.clone(),
        rebuilds: rebuilds.clone(),
    };
    let context = Context {
        with_accounts: true,
        clock: clock.clone(),
        messaging: Messaging::in_process(dispatcher.clone()),
        secrets: Secrets::drawn(),
    };
    let wired = guests_wiring::wire(&ports, &context);
    for listener in &wired.listeners {
        dispatcher.listen(listener.clone());
    }
    let prevented = Arc::new(HeardInvitingAgainPrevented::default());
    dispatcher.listen(prevented.clone());
    let forgotten = Arc::new(HeardGuestsForgotten::default());
    dispatcher.listen(forgotten.clone());
    let rebuilding = wired
        .chores
        .iter()
        .find(|chore| chore.named() == REBUILDING)
        .cloned()
        .expect("the feature should wire the rebuild of its lists");
    let guests = Guests {
        core: guests_wiring::core(&ports, &context),
        clock: clock.clone(),
        mailbox,
        known,
        invitations,
        who_joined,
        rebuilds,
        rebuilding,
        routes: wired.routes,
        outbox,
        consuming: DeliveryConsumer::new(dispatcher, deliveries, clock),
        invitation_events,
        secrets: context.secrets.clone(),
        prevented,
        forgotten,
        listeners: wired.listeners.clone(),
    };
    for message in [
        founded("project_loom", "account_ada"),
        joined("project_loom", 2, "account_otto", role::AUTHOR),
        joined("project_loom", 3, "account_bea", role::READER),
        founded("project_shuttle", "account_ada"),
    ] {
        guests.told(message).await;
    }
    for (copy, project, open_until) in [
        ("copy_loom", "project_loom", None),
        (
            "copy_closed",
            "project_loom",
            Some(clock::at(NOW - 60 * 60)),
        ),
        ("copy_shuttle", "project_shuttle", None),
    ] {
        heard_of(&guests.core, copy, project, open_until).await;
    }

    guests
}

/// A message another feature told about a project, as it goes out.
pub fn told_of(routing: &str, kind: &str, project: &str, version: u64, event: Value) -> Message {
    eventpublishing::published(
        routing,
        kind,
        project,
        version,
        event,
        &Agent::System,
        clock::at(NOW),
    )
}

/// The members telling that the project was founded by the account, its owner.
pub fn founded(project: &str, owner: &str) -> Message {
    told_of(
        FOUNDED,
        "members",
        project,
        1,
        json!({ "version": 1, "name": "FOUNDED", "owner": owner }),
    )
}

/// The members telling that the account joined the project in the role.
pub fn joined(project: &str, version: u64, account: &str, role: &str) -> Message {
    told_of(
        JOINED,
        "members",
        project,
        version,
        json!({ "version": version, "name": "JOINED", "account": account, "role": role }),
    )
}

pub async fn heard_of(
    guests: &GuestsCore,
    copy: &str,
    project: &str,
    open_until: Option<OffsetDateTime>,
) {
    guests
        .remember_reading_copy_opening(None, copy, project, open_until, Version::of(1))
        .await
        .expect("hearing of a copy should succeed");
}

pub fn on(copy: &str) -> SubjectDTO {
    SubjectDTO::ReadingCopy(copy.to_owned())
}

/// An invitation to a copy, for what it is for, letting anyone join and asking no password.
pub fn an_invitation(copy: &str, purpose: &str) -> MakeGuestInvitationsRequest {
    invitation_limited(copy, purpose, None)
}

/// An invitation to a copy, for what it is for, letting at most so many join and asking no password.
pub fn an_invitation_for(copy: &str, purpose: &str, at_most: u32) -> MakeGuestInvitationsRequest {
    invitation_limited(copy, purpose, Some(at_most))
}

fn invitation_limited(
    copy: &str,
    purpose: &str,
    at_most: Option<u32>,
) -> MakeGuestInvitationsRequest {
    MakeGuestInvitationsRequest {
        subject: on(copy),
        password: None,
        for_whom: ForWhomDTO::Anyone {
            purpose: purpose.to_owned(),
            at_most,
        },
    }
}

/// The answer to issuing invitations, read for the one link it made, as a link to pass on by hand is made alone.
pub trait IssuingAnswer {
    fn issued(&self) -> GuestInvitationDTO;
}

impl IssuingAnswer for TestResponse {
    fn issued(&self) -> GuestInvitationDTO {
        let mut issued = self.json::<Vec<IssuedInvitationResponse>>();
        assert_eq!(issued.len(), 1, "one invitation should be issued");

        issued.remove(0).invitation
    }
}

/// Where whoever follows a link asks what it leads to.
pub const INVITED_TO: &str = "/guests/invited-to";

/// A link followed by its token, as whoever follows it asks what it leads to.
pub fn following_link(token: &str) -> InvitedToRequest {
    InvitedToRequest {
        token: token.to_owned(),
    }
}

/// The kind of problem a response tells.
/// The link withdrawn, and long after deleted and forgotten, and whoever joined through it with it.
pub async fn forgotten(guests: &Guests, link: &GuestInvitationDTO) {
    guests
        .as_("account_ada")
        .post(&format!("/guests/invitations/{}/withdrawn", link.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    guests.settle().await;
    let withdrawn_at = guests.clock.now();
    guests
        .clock
        .set(withdrawn_at + guests_core::ENDED_KEPT_FOR + Duration::days(1));
    guests
        .core
        .delete_ended(100)
        .await
        .expect("deleting should succeed");
    guests.settle().await;
    guests.clock.set(
        withdrawn_at
            + guests_core::ENDED_KEPT_FOR
            + guests_core::DELETED_KEPT_FOR
            + Duration::days(2),
    );
    guests
        .core
        .forget_deleted(100)
        .await
        .expect("forgetting should succeed");
    guests.settle().await;
}

pub fn refusal(response: &TestResponse) -> String {
    response.json::<Value>()["type"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Hears that a copy of the loom project was extended, at a version later than it was heard of.
pub async fn extended(guests: &GuestsCore, copy: &str, open_until: OffsetDateTime, version: u64) {
    guests
        .remember_reading_copy_opening(
            None,
            copy,
            "project_loom",
            Some(open_until),
            Version::of(version),
        )
        .await
        .expect("hearing a copy extended should succeed");
}

/// Hears the name a copy was given, at a version later than it was heard of.
pub async fn named(guests: &GuestsCore, copy: &str, name: &str) {
    guests
        .remember_reading_copy_name(None, copy, "project_loom", name, Version::of(2))
        .await
        .expect("hearing a copy named should succeed");
}

/// Hears that an account signed up under a name.
pub async fn signed_up(guests: &GuestsCore, account: &str, name: &str) {
    guests
        .remember_account_name(None, &AccountId::from(account), name)
        .await
        .expect("hearing a sign-up should succeed");
}

/// The session a response begins on this device, as the cookie it sets holds it; none if it sets none.
pub fn guest_session_set(response: &TestResponse) -> Option<String> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|set| set.to_str().ok())
        .find(|set| set.starts_with(&format!("{GUEST_SESSION_COOKIE}=")))
        .map(str::to_owned)
}
