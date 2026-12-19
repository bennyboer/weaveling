use std::sync::{Arc, Mutex};

use access::{HearsAccess, InMemoryAccess, KeptAccess, Role};
use account_names::{HearsAccountNames, InMemoryAccountNames};
use admitting::Routes;
use async_trait::async_trait;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum_test::{TestResponse, TestServer};
use clock::{Clock, FixedClock};
use email::{AddressDigest, EmailAddress};
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, InMemoryEventStore, Version};
use guests_catalog::{
    InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
    InMemoryProjectNameCatalog, InMemorySubjectCatalog,
};
use guests_contract::{
    FORGOTTEN, ForWhomDTO, GUEST_SESSION_COOKIE, GuestEventDTO, GuestInvitationDTO,
    GuestInvitationEventDTO, INVITING_AGAIN_PREVENTED, IssuedInvitationResponse,
    MakeGuestInvitationsRequest, SubjectDTO,
};
use guests_core::{
    GuestInvitationEvent, GuestMailing, GuestsCore, KIND, KnownSubject, ProjectLink,
    ReadingCopyLink, SharedAs, Subject,
};
use inbox::InMemoryInbox;
use mailing::FakeMailbox;
use messaging::{
    DeliveryConsumer, Failure, Handler, InMemoryDeliveries, InProcessDispatcher, Message,
    WithoutInbox,
};
use outbox::{InMemoryOutbox, Outbox};
use serde_json::Value;
use speech::Language;
use throttling::InMemoryThrottles;
use time::{Duration, OffsetDateTime};
use transacting::InMemoryTransactions;
use wiring::{Context, Heard, Secrets};

/// When the tests' clock stands.
pub const NOW: i64 = 1_700_000_000;

/// Where the tests' instance is served, as its configuration tells it.
pub const SERVED_AT: &str = "https://weaveling.example.com";

/// The guests feature wired as it runs, its messages delivered to its own listeners once a test lets them settle.
pub struct Guests {
    pub core: GuestsCore,
    pub clock: Arc<FixedClock>,
    /// What was mailed, as the instance's mailer would have sent it.
    pub mailbox: Arc<FakeMailbox>,
    routes: Routes,
    outbox: Arc<InMemoryOutbox>,
    consuming: DeliveryConsumer,
    invitation_events: Arc<InMemoryEventStore<GuestInvitationEvent>>,
    secrets: Secrets,
    prevented: Arc<HeardInvitingAgainPrevented>,
    forgotten: Arc<HeardGuestsForgotten>,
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
    const WHEN_REFUSED: &'static str = "A guest forgotten was not heard by the tests.";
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
    const WHEN_REFUSED: &'static str = "An inviting again prevented was not heard by the tests.";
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

/// The guests feature at `NOW`, having heard that ada owns the loom project, otto writes it and bea reads it,
/// and that ada owns the shuttle project too; and of three copies: the loom, open, the closed one of the loom project,
/// closed an hour before `NOW`, and the shuttle, of the shuttle project.
pub async fn guests() -> Guests {
    assembled(true).await
}

/// The guests feature as `guests` has it, on an instance that mails nobody.
pub async fn guests_mailing_nobody() -> Guests {
    assembled(false).await
}

async fn assembled(mails: bool) -> Guests {
    let clock = Arc::new(FixedClock::new(clock::at(NOW)));
    let deliveries = Arc::new(InMemoryDeliveries::new());
    let dispatcher = Arc::new(InProcessDispatcher::queueing_to(deliveries.clone()));
    let outbox = Arc::new(InMemoryOutbox::new(dispatcher.clone(), clock.clone()));
    let mailbox = Arc::new(FakeMailbox::default());
    let invitation_events = Arc::new(InMemoryEventStore::enqueuing_to(
        outbox.clone(),
        guests_messaging::message_for,
    ));
    let ports = guests_wiring::Ports {
        invitations: Arc::new(InMemoryGuestInvitationCatalog::new()),
        subjects: Arc::new(InMemorySubjectCatalog::new()),
        names: Arc::new(InMemoryAccountNames::new()),
        project_names: Arc::new(InMemoryProjectNameCatalog::new()),
        guests: Arc::new(InMemoryGuestCatalog::new()),
        known_project_guests: Arc::new(guests_catalog::InMemoryKnownProjectGuestCatalog::new()),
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
        throttles: Arc::new(InMemoryThrottles::default()),
        mailing: mails.then(|| GuestMailing::through(mailbox.clone(), SERVED_AT)),
        transactions: Arc::new(InMemoryTransactions::new()),
        heard: Heard {
            access: KeptAccess::new(Arc::new(InMemoryAccess::new())),
            inbox: Arc::new(InMemoryInbox::new(clock.clone())),
        },
        outbox: outbox.clone(),
    };
    let context = Context {
        with_accounts: true,
        clock: clock.clone(),
        publisher: dispatcher.clone(),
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
    let guests = Guests {
        core: guests_wiring::core(&ports, &context),
        clock: clock.clone(),
        mailbox,
        routes: wired.routes,
        outbox,
        consuming: DeliveryConsumer::new(dispatcher, deliveries, clock),
        invitation_events,
        secrets: context.secrets.clone(),
        prevented,
        forgotten,
    };
    for (version, project, account, role) in [
        (1, "project_loom", "account_ada", Role::Owner),
        (2, "project_loom", "account_otto", Role::Author),
        (3, "project_loom", "account_bea", Role::Reader),
        (1, "project_shuttle", "account_ada", Role::Owner),
    ] {
        guests
            .core
            .remember_role(
                None,
                project,
                &AccountId::from(account),
                Version::of(version),
                Some(role),
            )
            .await
            .expect("hearing a role should succeed");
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

pub async fn heard_of(
    guests: &GuestsCore,
    copy: &str,
    project: &str,
    open_until: Option<OffsetDateTime>,
) {
    guests
        .remember_subject(
            None,
            &Subject::ReadingCopy(ReadingCopyLink::from(copy)),
            &KnownSubject {
                project: ProjectLink::from(project),
                open_until,
            },
            1,
        )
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
        .remember_subject(
            None,
            &Subject::ReadingCopy(ReadingCopyLink::from(copy)),
            &KnownSubject {
                project: ProjectLink::from("project_loom"),
                open_until: Some(open_until),
            },
            version,
        )
        .await
        .expect("hearing a copy extended should succeed");
}

/// Hears the name a copy was given, at a version later than it was heard of.
pub async fn named(guests: &GuestsCore, copy: &str, name: &str) {
    guests
        .remember_subject_name(
            None,
            &Subject::ReadingCopy(ReadingCopyLink::from(copy)),
            name,
            2,
        )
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
