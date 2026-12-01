mod forgetting;

use std::sync::Arc;

use access::{InMemoryAccess, KeptAccess};
use authorizing::Authorizer;
use chores::ForgetOldTombstones;
use eventsourcing::EventStore;
use guests_catalog::{
    InMemoryAccountNameCatalog, InMemoryGuestInvitationCatalog, InMemorySubjectCatalog,
};
use guests_core::{
    AccountNameCatalog, GuestInvitationCatalog, GuestInvitationEvent, GuestsCore, SubjectCatalog,
};
use guests_messaging::{
    CatalogueGuestInvitationListener, RememberAccountNamesListener, RememberReadingCopiesListener,
    RememberRolesListener, RememberStandingListener,
};
use inbox::{Hearing, InMemoryInbox, Inbox};
use outbox::Outbox;
use transacting::Transactions;
use wiring::{Context, EventSourced, Feature, Wired};

use crate::forgetting::{DeleteEndedGuestInvitations, ForgetDeletedGuestInvitations};

pub struct Ports {
    pub invitations: Arc<dyn GuestInvitationCatalog>,
    pub subjects: Arc<dyn SubjectCatalog>,
    pub names: Arc<dyn AccountNameCatalog>,
    pub events: Arc<dyn EventStore<GuestInvitationEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub access: KeptAccess,
    pub inbox: Arc<dyn Inbox>,
    pub outbox: Arc<dyn Outbox>,
}

pub fn core(ports: &Ports, context: &Context) -> GuestsCore {
    let authorizer: Arc<dyn Authorizer> = Arc::new(ports.access.clone());

    GuestsCore::new(
        ports.events.clone(),
        ports.invitations.clone(),
        ports.subjects.clone(),
        ports.names.clone(),
        ports.transactions.clone(),
        ports.access.clone(),
        authorizer,
        context.clock.clone(),
    )
}

pub fn wire(ports: &Ports, context: &Context) -> Wired {
    let hearing = Hearing::new(ports.transactions.clone(), ports.inbox.clone());
    let guests = core(ports, context);

    Wired::serving(guests_rest::router(guests.clone()))
        .serving_anyone(guests_rest::router_for_anyone(guests.clone()))
        .listening(vec![
            Arc::new(hearing.inboxed(CatalogueGuestInvitationListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberReadingCopiesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberAccountNamesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberRolesListener::new(guests.clone()))),
            Arc::new(hearing.inboxed(RememberStandingListener::new(guests.clone()))),
        ])
        .doing_chores(vec![
            Arc::new(DeleteEndedGuestInvitations::new(guests.clone())),
            Arc::new(ForgetDeletedGuestInvitations::new(guests.clone())),
            Arc::new(ForgetOldTombstones::new(
                "forget-old-guests-tombstones",
                chores::tombstones_by(move |before, at_most| {
                    let guests = guests.clone();
                    async move { guests.forget_tombstones_laid_before(before, at_most).await }
                }),
                context.clock.clone(),
            )),
            Arc::new(hearing.forgetting("forget-old-guests-hearings", context.clock.clone())),
        ])
}

/// What the guests feature keeps, in memory.
fn kept_in_memory(context: &Context) -> Ports {
    let EventSourced {
        events,
        transactions,
        outbox,
    } = EventSourced::in_memory(guests_messaging::message_for, context);

    Ports {
        invitations: Arc::new(InMemoryGuestInvitationCatalog::new()),
        subjects: Arc::new(InMemorySubjectCatalog::new()),
        names: Arc::new(InMemoryAccountNameCatalog::new()),
        events,
        transactions,
        access: KeptAccess::new(Arc::new(InMemoryAccess::new())),
        inbox: Arc::new(InMemoryInbox::new(context.clock.clone())),
        outbox,
    }
}

pub struct GuestsFeature;

impl Feature for GuestsFeature {
    const NAME: &'static str = "guests";

    type Ports = Ports;

    fn in_memory(context: &Context) -> Ports {
        kept_in_memory(context)
    }

    #[cfg(feature = "postgres")]
    fn on_postgres(pool: sqlx::PgPool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_postgres(
            &pool,
            guests_store::codec(),
            guests_messaging::message_for,
            context,
        );

        Ok(Ports {
            invitations: Arc::new(guests_catalog::PostgresGuestInvitationCatalog::new(
                pool.clone(),
            )),
            subjects: Arc::new(guests_catalog::PostgresSubjectCatalog::new(pool.clone())),
            names: Arc::new(guests_catalog::PostgresAccountNameCatalog::new(
                pool.clone(),
            )),
            events,
            transactions,
            access: KeptAccess::new(Arc::new(access::PostgresAccess::new(pool))),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
            outbox,
        })
    }

    #[cfg(feature = "postgres")]
    fn postgres_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::postgres::migrations(),
            outbox::postgres::migrations(),
            guests_catalog::postgres::migrations(),
            inbox::postgres::migrations(),
            access::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    fn on_sqlite(pool: sqlx::SqlitePool, context: &Context) -> Result<Ports, wiring::Unprepared> {
        let EventSourced {
            events,
            transactions,
            outbox,
        } = EventSourced::on_sqlite(
            &pool,
            guests_store::codec(),
            guests_messaging::message_for,
            context,
        );

        Ok(Ports {
            invitations: Arc::new(guests_catalog::SqliteGuestInvitationCatalog::new(
                pool.clone(),
            )),
            subjects: Arc::new(guests_catalog::SqliteSubjectCatalog::new(pool.clone())),
            names: Arc::new(guests_catalog::SqliteAccountNameCatalog::new(pool.clone())),
            events,
            transactions,
            access: KeptAccess::new(Arc::new(access::SqliteAccess::new(pool))),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
            outbox,
        })
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_schema() -> Vec<sqlx::migrate::Migrator> {
        vec![
            eventsourcing::sqlite::migrations(),
            outbox::sqlite::migrations(),
            guests_catalog::sqlite::migrations(),
            inbox::sqlite::migrations(),
            access::sqlite::migrations(),
        ]
    }

    fn outbox(ports: &Ports) -> Option<Arc<dyn Outbox>> {
        Some(ports.outbox.clone())
    }

    fn wire(ports: &Ports, context: &Context) -> Wired {
        wire(ports, context)
    }
}

#[cfg(test)]
mod tests {
    use clock::FixedClock;
    use messaging::FakePublisher;
    use time::OffsetDateTime;

    use super::*;

    #[test]
    fn the_feature_lists_invitations_and_hears_reading_copies_names_and_who_may_invite_guests() {
        // given: what the feature is wired with
        let context = Context {
            with_accounts: true,
            clock: Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
            publisher: Arc::new(FakePublisher::default()),
        };

        // when: it is wired
        let wired = GuestsFeature::wire(&GuestsFeature::in_memory(&context), &context);

        // then: it hears the reading copies, the accounts' names, the roles and the projects' standing
        let named: Vec<String> = wired
            .listeners
            .iter()
            .map(|listener| listener.named().as_str().to_owned())
            .collect();
        assert_eq!(
            named,
            [
                "catalogue-guest-invitation",
                "guests-remember-reading-copies",
                "guests-remember-account-names",
                "guests-remember-roles",
                "guests-remember-standing",
            ]
        );
        // and: deletes the invitations ended long ago, and forgets those deleted long ago, as chores
        assert_eq!(
            wired
                .chores
                .iter()
                .map(|chore| chore.named())
                .collect::<Vec<_>>(),
            [
                "delete-ended-guest-invitations",
                "forget-deleted-guest-invitations",
                "forget-old-guests-tombstones",
                "forget-old-guests-hearings"
            ]
        );
    }
}
