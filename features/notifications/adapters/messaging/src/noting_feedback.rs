use async_trait::async_trait;
use eventpublishing::PublishedAgent;
use eventsourcing::AccountId;
use feedback_contract::{
    FeedbackEventDTO, SUBMITTED, SharedSubjectDTO, SubjectDTO, SubmissionDTO, WatcherDTO,
};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{
    About, FeedbackLink, GuestGiver, NoticeId, NotificationsCore, ProjectLink, ReadingCopyLink,
    Recipient, Sharable, SubmissionLink,
};
use projects_contract::context::PROJECT;
use transactions::Transaction;

use crate::noting::AN_ACCOUNT;

/// Notes, for each watcher a submission of feedback tells, the one notice of it, however many of its pieces are heard:
/// whoever gave it, its project, the reading copy it was given on, and how many comments and remarks it held there.
/// A reply, sent in a submission of its own on its thread, is noted as a reply, leading to the thread.
/// Whoever gave it as a guest to the project is named so, a guest without an account by the name they went by.
/// A piece in no submission tells nobody.
pub struct NoteFeedbackGivenListener {
    notifications: NotificationsCore,
}

impl NoteFeedbackGivenListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for NoteFeedbackGivenListener {
    const NAME: &'static str = "note-feedback-given";
    const LISTENS_TO: &'static [&'static str] = &[SUBMITTED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let FeedbackEventDTO::Submitted { submission } = told.event.body else {
            return Err("this tells of no feedback submitted".into());
        };
        let Some(submission) = submission else {
            return Ok(());
        };
        let project = told
            .context
            .get(PROJECT)
            .ok_or("a submission tells no project")?;
        let Ok([subject]) = <[SubjectDTO; 1]>::try_from(
            SubjectDTO::listed(&submission.subject).unwrap_or_default(),
        ) else {
            return Err("a submission tells no subject it was given on".into());
        };
        let by = by_of(&told.agent);
        let by_a_guest = submission.by_a_guest.as_ref().map(|guest| GuestGiver {
            name: guest.name.clone(),
        });
        let copy = match subject {
            SubjectDTO::ReadingCopy(copy) => copy,
            SubjectDTO::Feedback(thread) => {
                return crate::noting_feedback::replied(
                    &self.notifications,
                    transaction,
                    Replied {
                        project,
                        thread: &thread,
                        submission: &submission,
                        by: &by,
                        by_a_guest: &by_a_guest,
                    },
                )
                .await;
            }
        };

        for WatcherDTO::Account { account, .. } in &submission.watchers {
            self.notifications
                .note_once(
                    Some(&mut *transaction),
                    Recipient::Account(AccountId::from(account.as_str())),
                    About::FeedbackGiven {
                        project: ProjectLink::from(project.as_str()),
                        on: Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str())),
                        submission: SubmissionLink::from(submission.id.as_str()),
                        comments: submission.comments,
                        remarks: submission.remarks,
                        by: by.clone(),
                        by_a_guest: by_a_guest.clone(),
                    },
                    NoticeId::of_submission(&submission.id, account),
                )
                .await?;
        }

        Ok(())
    }
}

/// Whoever gave a piece, where it was an account.
fn by_of(agent: &PublishedAgent) -> Option<AccountId> {
    (agent.kind == AN_ACCOUNT)
        .then(|| agent.id.clone())
        .flatten()
        .map(AccountId::from)
}

/// A reply heard, as its notice tells it: in which project and thread, in which submission, and by whom.
struct Replied<'a> {
    project: &'a str,
    thread: &'a str,
    submission: &'a SubmissionDTO,
    by: &'a Option<AccountId>,
    by_a_guest: &'a Option<GuestGiver>,
}

/// Notes, for each watcher of a thread a reply tells, the one notice of it, leading to the thread:
/// for an account outside the project, in the subject shared with it, where it reads the thread.
async fn replied(
    notifications: &NotificationsCore,
    transaction: &mut Transaction,
    reply: Replied<'_>,
) -> Result<(), Failure> {
    for WatcherDTO::Account {
        account,
        as_guest_in,
    } in &reply.submission.watchers
    {
        notifications
            .note_once(
                Some(&mut *transaction),
                Recipient::Account(AccountId::from(account.as_str())),
                About::Replied {
                    project: ProjectLink::from(reply.project),
                    thread: FeedbackLink::from(reply.thread),
                    submission: SubmissionLink::from(reply.submission.id.as_str()),
                    by: reply.by.clone(),
                    by_a_guest: reply.by_a_guest.clone(),
                    as_guest_in: as_guest_in.as_ref().map(|shared| match shared {
                        SharedSubjectDTO::ReadingCopy(copy) => {
                            Sharable::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
                        }
                    }),
                },
                NoticeId::of_submission(&reply.submission.id, account),
            )
            .await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventpublishing::published_in;
    use eventsourcing::{Agent, InMemoryEventStore};
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{FakePublisher, Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_contract::{NOTED, NoticeEventDTO};
    use outbox::{InMemoryOutbox, Outbox};
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use notifications_core::AddressKey;

    use super::*;

    use notifications_core::{AccountParts, InMemoryAccountPeople, NotificationStores};

    struct Bench {
        told: Arc<InMemoryOutbox>,
        heard: Arc<FakePublisher>,
        notifications: NotificationsCore,
        listener: Inboxed<NoteFeedbackGivenListener>,
    }

    fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let heard = Arc::new(FakePublisher::default());
        let told = Arc::new(InMemoryOutbox::new(heard.clone(), clock.clone()));
        let transactions = Arc::new(InMemoryTransactions::new());
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::enqueuing_to(
                    told.clone(),
                    crate::message_for,
                )),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: transactions.clone(),
                catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
            clock.clone(),
            AddressKey::drawn(),
        );

        Bench {
            listener: Inboxed::new(
                NoteFeedbackGivenListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
            told,
            heard,
        }
    }

    /// A piece of otto's submitted, carrying the submission, or none, as a reply does.
    fn submitted(piece: &str, submission: Value) -> Message {
        Message::opening(
            RoutingKey::parse(SUBMITTED).expect("a declared key"),
            json!({
                "event": { "version": 0, "name": "SUBMITTED", "submission": submission },
                "aggregate": { "id": piece, "kind": "feedback", "version": 2 },
                "agent": { "kind": "account", "id": "account_otto" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": { "project": "project_1" },
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    /// Otto's submission on copy 1, of one comment and two remarks, telling ada and bea.
    fn submission_by_otto() -> Value {
        json!({
            "id": "submission_1",
            "subject": "reading_copy:copy_1",
            "comments": 1,
            "remarks": 2,
            "watchers": [{ "account": "account_ada" }, { "account": "account_bea" }],
        })
    }

    /// Whom a notice was noted for, and what about, in the order noted.
    async fn noted(bench: &Bench) -> Vec<(String, About)> {
        bench
            .told
            .deliver(100)
            .await
            .expect("an outbox in memory always delivers");
        let mut noted = Vec::new();
        for message in bench.heard.heard() {
            if message.routing.to_string() != NOTED {
                continue;
            }
            let published =
                published_in::<NoticeEventDTO>(&message).expect("a noted notice is published");
            let NoticeEventDTO::Noted {
                account: Some(account),
                ..
            } = published.event.body
            else {
                continue;
            };
            let standing = bench
                .notifications
                .read(
                    &published.aggregate.id,
                    &Agent::Account(AccountId::from(account.as_str())),
                )
                .await
                .expect("the notice is its account's to read");
            noted.push((account, standing.state.about().clone()));
        }

        noted
    }

    fn given_by_otto() -> About {
        About::FeedbackGiven {
            project: ProjectLink::from("project_1"),
            on: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            submission: SubmissionLink::from("submission_1"),
            comments: 1,
            remarks: 2,
            by: Some(AccountId::from("account_otto")),
            by_a_guest: None,
        }
    }

    #[tokio::test]
    async fn each_watcher_is_noted_a_submission_once_however_many_of_its_pieces_are_heard() {
        // given: the workbench
        let bench = a_workbench();

        // when: the three pieces of otto's submission are heard, one of them twice
        for piece in ["feedback_1", "feedback_2", "feedback_3", "feedback_2"] {
            bench
                .listener
                .handle(&submitted(piece, submission_by_otto()))
                .await
                .expect("a piece submitted is taken in");
        }

        // then: ada and bea are each noted it once, with the copy, its counts and who gave it
        assert_eq!(
            noted(&bench).await,
            vec![
                ("account_ada".to_owned(), given_by_otto()),
                ("account_bea".to_owned(), given_by_otto()),
            ]
        );
    }

    #[tokio::test]
    async fn a_piece_in_no_submission_tells_nobody() {
        // given: the workbench
        let bench = a_workbench();

        // when: a reply, sent at once in no submission, is heard
        bench
            .listener
            .handle(&submitted("feedback_9", Value::Null))
            .await
            .expect("a reply is taken in");

        // then: nobody is noted anything
        assert!(noted(&bench).await.is_empty());
    }

    #[tokio::test]
    async fn each_watcher_of_a_thread_is_noted_a_reply_on_it_once() {
        // given: the workbench
        let bench = a_workbench();
        let reply = submitted(
            "feedback_9",
            json!({
                "id": "submission_2",
                "subject": "feedback:feedback_1",
                "comments": 1,
                "remarks": 0,
                "watchers": [{ "account": "account_ada" }],
            }),
        );

        // when: otto's reply on the thread of feedback 1 is heard, twice
        for _ in 0..2 {
            bench
                .listener
                .handle(&reply)
                .await
                .expect("a reply is taken in");
        }

        // then: ada is noted it once, leading to the thread
        assert_eq!(
            noted(&bench).await,
            vec![(
                "account_ada".to_owned(),
                About::Replied {
                    project: ProjectLink::from("project_1"),
                    thread: FeedbackLink::from("feedback_1"),
                    submission: SubmissionLink::from("submission_2"),
                    by: Some(AccountId::from("account_otto")),
                    by_a_guest: None,
                    as_guest_in: None,
                }
            )]
        );
    }

    /// A reply of priya's, a guest without an account, on the thread of feedback 1.
    fn reply_by_priya(submission: Value) -> Message {
        Message::opening(
            RoutingKey::parse(SUBMITTED).expect("a declared key"),
            json!({
                "event": { "version": 0, "name": "SUBMITTED", "submission": submission },
                "aggregate": { "id": "feedback_9", "kind": "feedback", "version": 2 },
                "agent": { "kind": "guest", "id": "guest_priya" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": { "project": "project_1" },
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn a_reply_names_a_guest_who_gave_it_and_leads_an_account_outside_the_project_to_the_copy_shared_with_it()
     {
        // given: the workbench
        let bench = a_workbench();
        let reply = reply_by_priya(json!({
            "id": "submission_3",
            "subject": "feedback:feedback_1",
            "comments": 1,
            "remarks": 0,
            "watchers": [
                { "account": "account_ada" },
                { "account": "account_marta", "as_guest_in": { "kind": "reading-copy", "id": "copy_1" } },
            ],
            "by_a_guest": { "name": "Priya" },
        }));

        // when: priya's reply on the thread of feedback 1 is heard
        bench
            .listener
            .handle(&reply)
            .await
            .expect("a reply is taken in");

        // then: ada and marta are noted it, by priya as a guest, marta in the copy shared with her
        let by_priya = |as_guest_in: Option<Sharable>| About::Replied {
            project: ProjectLink::from("project_1"),
            thread: FeedbackLink::from("feedback_1"),
            submission: SubmissionLink::from("submission_3"),
            by: None,
            by_a_guest: Some(GuestGiver {
                name: Some("Priya".to_owned()),
            }),
            as_guest_in,
        };
        assert_eq!(
            noted(&bench).await,
            vec![
                ("account_ada".to_owned(), by_priya(None)),
                (
                    "account_marta".to_owned(),
                    by_priya(Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))))
                ),
            ]
        );
    }

    #[tokio::test]
    async fn feedback_given_by_a_guest_names_them_as_one() {
        // given: the workbench
        let bench = a_workbench();
        let given = reply_by_priya(json!({
            "id": "submission_4",
            "subject": "reading_copy:copy_1",
            "comments": 2,
            "remarks": 0,
            "watchers": [{ "account": "account_ada" }],
            "by_a_guest": { "name": "Priya" },
        }));

        // when: priya's submission on copy 1 is heard
        bench
            .listener
            .handle(&given)
            .await
            .expect("a submission is taken in");

        // then: ada is noted it, by priya as a guest
        assert_eq!(
            noted(&bench).await,
            vec![(
                "account_ada".to_owned(),
                About::FeedbackGiven {
                    project: ProjectLink::from("project_1"),
                    on: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
                    submission: SubmissionLink::from("submission_4"),
                    comments: 2,
                    remarks: 0,
                    by: None,
                    by_a_guest: Some(GuestGiver {
                        name: Some("Priya".to_owned()),
                    }),
                }
            )]
        );
    }
}
