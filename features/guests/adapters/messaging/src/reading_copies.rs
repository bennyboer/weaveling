use guests_core::{GuestsCore, KnownSubject, ProjectLink, ReadingCopyLink, Subject};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use projects_contract::context::PROJECT;
use readings_contract::{DELETED, EXTENDED, MADE, ReadingCopyEventDTO};
use transacting::Transaction;

/// Hears each reading copy made, extended and deleted, so the guests feature knows the project a copy is of
/// and until when it is open; once a copy is deleted, its links are forgotten with it.
pub struct RememberReadingCopiesListener {
    guests: GuestsCore,
}

impl RememberReadingCopiesListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait::async_trait]
impl KeptHandler for RememberReadingCopiesListener {
    const NAME: &'static str = "guests-remember-reading-copies";
    const LISTENS_TO: &'static [&'static str] = &[MADE, EXTENDED, DELETED];
    const WHEN_REFUSED: &'static str = "A reading copy made, extended or deleted did not reach the guests feature. It may not be shared by links, may be after it closed, or a deleted copy's links may be left behind.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<ReadingCopyEventDTO>(message)?;
        let subject = Subject::ReadingCopy(ReadingCopyLink::from(told.aggregate.id.as_str()));
        let open_until = match told.event.body {
            ReadingCopyEventDTO::Made { open_until, .. }
            | ReadingCopyEventDTO::Extended { open_until, .. } => open_until,
            ReadingCopyEventDTO::Deleted => {
                return Ok(self
                    .guests
                    .subject_gone(Some(transaction), &subject, message.occurred_at)
                    .await?);
            }
            ReadingCopyEventDTO::Renamed { .. } => {
                return Err("a copy renamed tells the guests nothing".into());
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

        Ok(self
            .guests
            .subject_heard(
                Some(transaction),
                &subject,
                &KnownSubject {
                    project: ProjectLink::from(project.as_str()),
                    open_until,
                },
                told.aggregate.version,
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use access::{InMemoryAccess, KeptAccess};
    use clock::FixedClock;
    use eventsourcing::InMemoryEventStore;
    use guests_catalog::{InMemoryGuestInvitationCatalog, InMemorySubjectCatalog};
    use guests_core::SubjectCatalog;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use transacting::InMemoryTransactions;

    use super::*;

    struct Bench {
        subjects: Arc<InMemorySubjectCatalog>,
        listener: Inboxed<RememberReadingCopiesListener>,
    }

    fn a_workbench() -> Bench {
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let subjects = Arc::new(InMemorySubjectCatalog::new());
        let access = KeptAccess::new(Arc::new(InMemoryAccess::new()));
        let guests = GuestsCore::new(
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryGuestInvitationCatalog::new()),
            subjects.clone(),
            transactions.clone(),
            access.clone(),
            Arc::new(access),
            clock.clone(),
        );

        Bench {
            subjects,
            listener: Inboxed::new(
                RememberReadingCopiesListener::new(guests),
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
    async fn a_copy_made_and_extended_is_known_with_its_project_until_it_is_deleted() {
        // given: the listener remembering reading copies
        let bench = a_workbench();

        // when: a copy is made, open with no end, then extended to close in 2023
        for message in [
            told(
                MADE,
                json!({ "version": 0, "name": "MADE", "copy_name": "Draft", "extent": { "kind": "book" }, "open_until": null, "deleted_on": null }),
                1,
            ),
            told(
                EXTENDED,
                json!({ "version": 0, "name": "EXTENDED", "open_until": "2023-01-01T00:00:00Z", "deleted_on": null }),
                2,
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

        // when: it is deleted
        bench
            .listener
            .handle(&told(
                DELETED,
                json!({ "version": 0, "name": "DELETED" }),
                3,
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

    #[tokio::test]
    async fn a_copy_renamed_is_not_heard() {
        // expect: only a copy made, extended or deleted is heard
        let listener = a_workbench().listener;
        assert!(listener.hears(&RoutingKey::parse(MADE).expect("a declared key")));
        assert!(
            !listener
                .hears(&RoutingKey::parse(readings_contract::RENAMED).expect("a declared key"))
        );
    }
}
