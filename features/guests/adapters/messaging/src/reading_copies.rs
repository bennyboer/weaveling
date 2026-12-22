use std::sync::Arc;

use clock::Clock;
use guests_core::{GuestsCore, KnownSubject, ProjectLink, ReadingCopyLink, Subject};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use projects_contract::context::PROJECT;
use readings_contract::{DELETED, EXTENDED, MADE, RENAMED, ReadingCopyEventDTO};
use transacting::Transaction;

use crate::pending::{SEND_PENDING, SendPendingDTO};

/// Hears each reading copy made, renamed, extended and deleted, so the guests feature knows the project a copy is of,
/// its name and until when it is open; once a copy is deleted, its invitations are deleted with it.
/// Once a copy is made, `follow-up.guest-invitation.send-pending` is put in the outbox in the same transaction,
/// so whoever was invited to it before it was heard of is invited.
pub struct RememberReadingCopiesListener {
    guests: GuestsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl RememberReadingCopiesListener {
    pub fn new(guests: GuestsCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            guests,
            outbox,
            clock,
        }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberReadingCopiesListener {
    const NAME: &'static str = "guests-remember-reading-copies";
    const LISTENS_TO: &'static [&'static str] = &[MADE, RENAMED, EXTENDED, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ReadingCopyEventDTO>(message)?;
        let subject = Subject::ReadingCopy(ReadingCopyLink::from(told.aggregate.id.as_str()));
        let version = told.aggregate.version;
        let made = matches!(told.event.body, ReadingCopyEventDTO::Made { .. });
        let open_until = match told.event.body {
            ReadingCopyEventDTO::Made {
                name, open_until, ..
            } => {
                self.guests
                    .remember_subject_name(Some(&mut *transaction), &subject, &name, version)
                    .await?;
                open_until
            }
            ReadingCopyEventDTO::Extended { open_until, .. } => open_until,
            ReadingCopyEventDTO::Renamed { name } => {
                return Ok(self
                    .guests
                    .remember_subject_name(Some(transaction), &subject, &name, version)
                    .await?);
            }
            ReadingCopyEventDTO::Deleted => {
                return Ok(self
                    .guests
                    .forget_subject(Some(transaction), &subject, message.occurred_at)
                    .await?);
            }
        };
        let project = told
            .context
            .get(PROJECT)
            .ok_or("a reading copy's message tells no project")?;
        let open_until = match open_until {
            Some(until) => {
                Some(clock::text::read(&until).ok_or("a reading copy is open until no time")?)
            }
            None => None,
        };

        self.guests
            .remember_subject(
                Some(&mut *transaction),
                &subject,
                &KnownSubject {
                    project: ProjectLink::from(project.as_str()),
                    open_until,
                },
                version,
            )
            .await?;
        if made {
            self.outbox
                .enqueue_follow_up_within(
                    transaction,
                    Origin::unversioned(&told.aggregate.id, "reading-copy"),
                    message,
                    SEND_PENDING,
                    &SendPendingDTO {
                        reading_copy: told.aggregate.id.clone(),
                    },
                    self.clock.now(),
                )
                .await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use access::{AccessAuthorizer, InMemoryAccess};
    use accounts_support::InMemoryAccountPeople;
    use clock::FixedClock;
    use email::AddressKey;
    use eventsourcing::InMemoryEventStore;
    use guests_catalog::{
        InMemoryGuestCatalog, InMemoryGuestInvitationCatalog, InMemoryGuestSessions,
        InMemorySubjectCatalog,
    };
    use guests_core::SubjectCatalog;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use outbox::InMemoryOutbox;
    use serde_json::{Value, json};
    use throttling::InMemoryThrottles;
    use time::OffsetDateTime;
    use transacting::InMemoryTransactions;

    use tombstones::InMemoryTombstones;

    use super::*;

    use guests_core::{AccountParts, Guards, GuestStores, ProjectParts, Remembered};
    use projects_support::InMemoryKnownProjects;

    struct Bench {
        subjects: Arc<InMemorySubjectCatalog>,
        listener: Inboxed<RememberReadingCopiesListener>,
    }

    fn a_workbench() -> Bench {
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let tombstones = InMemoryTombstones::new();
        let transactions = Arc::new(InMemoryTransactions::new());
        let subjects = Arc::new(InMemorySubjectCatalog::new(tombstones.clone()));
        let access = AccessAuthorizer::new(Arc::new(InMemoryAccess::new()));
        let guests = GuestsCore::new(
            GuestStores {
                invitation_store: Arc::new(InMemoryEventStore::new()),
                guest_store: Arc::new(InMemoryEventStore::new()),
                known_project_guest_store: Arc::new(InMemoryEventStore::new()),
                invitations: Arc::new(InMemoryGuestInvitationCatalog::new(tombstones.clone())),
                subjects: subjects.clone(),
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
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                access: access.clone(),
                blocks: Arc::new(guests_catalog::InMemoryKnownBlocks::new(tombstones.clone())),
            },
            Guards {
                authorizer: Arc::new(access),
                throttles: Arc::new(InMemoryThrottles::default()),
                address_key: AddressKey::drawn(),
            },
            clock.clone(),
        );

        Bench {
            subjects,
            listener: Inboxed::new(
                RememberReadingCopiesListener::new(
                    guests,
                    Arc::new(InMemoryOutbox::new(
                        Arc::new(FakePublisher::default()),
                        clock.clone(),
                    )),
                    clock.clone(),
                ),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
        }
    }

    fn told(key: &str, body: Value, version: u64) -> Message {
        Message::opening(
            RoutingKey::parse(key).expect("a declared key"),
            json!({
                "event": body,
                "aggregate": { "id": "copy_loom", "kind": "reading-copy", "version": version },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": { "project": "project_loom" },
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn the_loom() -> Subject {
        Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
    }

    #[tokio::test]
    async fn a_copy_made_renamed_and_extended_is_known_with_its_project_and_name_until_it_is_deleted()
     {
        // given: the listener remembering reading copies
        let bench = a_workbench();

        // when: a copy is made as Draft, open with no end, renamed, then extended to close in 2023
        for message in [
            told(
                MADE,
                json!({ "version": 0, "name": "MADE", "copy_name": "Draft", "extent": { "kind": "book" }, "open_until": null, "deleted_on": null }),
                1,
            ),
            told(
                RENAMED,
                json!({ "version": 0, "name": "RENAMED", "copy_name": "Chapters 1–3" }),
                2,
            ),
            told(
                EXTENDED,
                json!({ "version": 0, "name": "EXTENDED", "open_until": "2023-01-01T00:00:00Z", "deleted_on": null }),
                3,
            ),
        ] {
            bench
                .listener
                .handle(&message)
                .await
                .expect("hearing a copy should succeed");
        }

        // then: it is known as last told, in its project
        assert_eq!(
            bench
                .subjects
                .known(&the_loom())
                .await
                .expect("the list answers"),
            Some(KnownSubject {
                project: ProjectLink::from("project_loom"),
                open_until: clock::text::read("2023-01-01T00:00:00Z"),
            })
        );
        // and: named as last renamed
        assert_eq!(
            bench
                .subjects
                .name_of(None, &the_loom())
                .await
                .expect("the list answers")
                .as_deref(),
            Some("Chapters 1–3")
        );

        // when: it is deleted
        bench
            .listener
            .handle(&told(
                DELETED,
                json!({ "version": 0, "name": "DELETED" }),
                4,
            ))
            .await
            .expect("hearing a copy deleted should succeed");

        // then: it is known no more
        assert_eq!(
            bench
                .subjects
                .known(&the_loom())
                .await
                .expect("the list answers"),
            None
        );
    }
}
