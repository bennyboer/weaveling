use comments_contract::{
    AboutDTO, AccountAsGuestDTO, CommentEventDTO, GuestGiverDTO, LiveWorkPlaceDTO, QuoteDTO,
    QuotedDTO, ReadingCopyPlaceDTO, SharedSubjectDTO, SubjectDTO, SubmissionDTO, WatcherDTO,
    WatchesEventDTO,
};
use comments_core::{
    About, CommentEvent, LiveWorkPlace, Mentioned, MentionedReader, Quote, Quoted,
    ReadingCopyPlace, SharedSubject, Subject, Watcher, WatchesEvent,
};
use eventsourcing::Recorded;
use messaging::Message;

/// The message an event of an account's watches goes out as; a snapshot goes out as none.
pub fn watches_message_for(happened: &Recorded<WatchesEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_watches_event_dto)
}

fn to_watches_event_dto(event: &WatchesEvent) -> Option<WatchesEventDTO> {
    Some(match event {
        WatchesEvent::Watched { subject } => WatchesEventDTO::Watched {
            subject: crate::publishing::to_subject_name(subject),
        },
        WatchesEvent::StoppedWatching { subject } => WatchesEventDTO::StoppedWatching {
            subject: crate::publishing::to_subject_name(subject),
        },
        WatchesEvent::Snapshotted { .. } => return None,
    })
}

/// A subject as `subjects=` names it: `reading_copy:<id>` or `comments:<id>`.
fn to_subject_name(subject: &Subject) -> String {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
        Subject::Comment(piece) => SubjectDTO::Comment(piece.to_string()),
        Subject::LiveWork(project) => SubjectDTO::LiveWork(project.to_string()),
    }
    .to_string()
}

/// The message a comment's event goes out as; a snapshot goes out as none.
pub fn message_for(happened: &Recorded<CommentEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

fn to_quote_dto(quote: &Quote) -> QuoteDTO {
    QuoteDTO {
        passage: quote.passage.clone(),
        said: quote
            .said
            .iter()
            .map(|stretch| match stretch {
                Quoted::Text(text) => QuotedDTO::Text(text.clone()),
                Quoted::Mention(Mentioned::Account(account)) => {
                    QuotedDTO::Account(account.to_string())
                }
                Quoted::Mention(Mentioned::Guest(guest)) => QuotedDTO::Guest(guest.to_string()),
            })
            .collect(),
    }
}

fn to_event_dto(event: &CommentEvent) -> Option<CommentEventDTO> {
    Some(match event {
        CommentEvent::Drafted { about, .. } => CommentEventDTO::Drafted {
            about: to_about_dto(about),
        },
        CommentEvent::Reworded(_) => CommentEventDTO::Reworded,
        CommentEvent::Submitted { submission } => CommentEventDTO::Submitted {
            submission: submission.as_ref().map(|submission| SubmissionDTO {
                id: submission.id.to_string(),
                subject: crate::publishing::to_subject_name(&submission.subject),
                comments: submission.comments,
                watchers: submission
                    .watchers
                    .iter()
                    .map(|watcher| WatcherDTO::Account {
                        account: watcher.account().to_string(),
                        as_guest_in: match watcher {
                            Watcher::Account(_) => None,
                            Watcher::AccountAsGuest { subject, .. } => {
                                Some(to_shared_subject_dto(subject))
                            }
                        },
                    })
                    .collect(),
                by_a_guest: submission.by_a_guest.as_ref().map(|giver| GuestGiverDTO {
                    name: giver.name.clone(),
                }),
            }),
        },
        CommentEvent::VisibilityChanged(_) => CommentEventDTO::VisibilityChanged,
        CommentEvent::MarkedDone => CommentEventDTO::MarkedDone,
        CommentEvent::MarkedNotDone => CommentEventDTO::MarkedNotDone,
        CommentEvent::Trashed { until, told } => CommentEventDTO::Trashed {
            until: clock::text::serialize(*until),
            title: told.title.clone(),
            on: told.on.as_ref().map(to_subject_name),
            replies: told.replies,
            private: told.private,
        },
        CommentEvent::Restored => CommentEventDTO::Restored,
        CommentEvent::Deleted => CommentEventDTO::Deleted,
        CommentEvent::Erased => CommentEventDTO::Erased,
        CommentEvent::Mentioned { readers, quote } => CommentEventDTO::Mentioned {
            quote: Some(crate::publishing::to_quote_dto(quote)),
            accounts: readers
                .iter()
                .filter_map(|who| match who {
                    MentionedReader::Account(account)
                    | MentionedReader::AccountAsGuest { account, .. } => Some(account.to_string()),
                    MentionedReader::Guest(_) => None,
                })
                .collect(),
            guests: readers
                .iter()
                .filter_map(|who| match who {
                    MentionedReader::Guest(guest) => Some(guest.to_string()),
                    MentionedReader::Account(_) | MentionedReader::AccountAsGuest { .. } => None,
                })
                .collect(),
            accounts_as_guests: readers
                .iter()
                .filter_map(|who| match who {
                    MentionedReader::AccountAsGuest { account, subject } => {
                        Some(AccountAsGuestDTO {
                            account: account.to_string(),
                            subject: to_shared_subject_dto(subject),
                        })
                    }
                    MentionedReader::Account(_) | MentionedReader::Guest(_) => None,
                })
                .collect(),
        },
        CommentEvent::Snapshotted { .. } => return None,
    })
}

fn to_shared_subject_dto(subject: &SharedSubject) -> SharedSubjectDTO {
    match subject {
        SharedSubject::ReadingCopy(copy) => SharedSubjectDTO::ReadingCopy(copy.to_string()),
    }
}

fn to_about_dto(about: &About) -> AboutDTO {
    match about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => AboutDTO::ReadingCopy {
            reading_copy: reading_copy.to_string(),
            place: match place {
                ReadingCopyPlace::Passage {
                    scene,
                    block_path,
                    from,
                    to,
                    quote,
                } => ReadingCopyPlaceDTO::Passage {
                    scene: scene.to_string(),
                    block_path: block_path.indices().to_vec(),
                    from: *from,
                    to: *to,
                    quote: quote.clone(),
                },
                ReadingCopyPlace::Scene(scene) => ReadingCopyPlaceDTO::Scene {
                    scene: scene.to_string(),
                },
                ReadingCopyPlace::Section(section) => ReadingCopyPlaceDTO::Section {
                    section: section.to_string(),
                },
                ReadingCopyPlace::Whole => ReadingCopyPlaceDTO::Whole,
            },
        },
        About::LiveWork { project, place } => AboutDTO::LiveWork {
            project: project.to_string(),
            place: match place {
                LiveWorkPlace::Passage { scene, quote } => LiveWorkPlaceDTO::Passage {
                    scene: scene.to_string(),
                    quote: quote.clone(),
                },
                LiveWorkPlace::Scene(scene) => LiveWorkPlaceDTO::Scene {
                    scene: scene.to_string(),
                },
                LiveWorkPlace::Section(section) => LiveWorkPlaceDTO::Section {
                    section: section.to_string(),
                },
            },
        },
        About::Comment {
            comment: comments, ..
        } => AboutDTO::Comment {
            comment: comments.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use comments_contract::{
        DELETED, DRAFTED, ERASED, EVERY_COMMENT, MARKED_DONE, MARKED_NOT_DONE, MENTIONED, RESTORED,
        REWORDED, SUBMITTED, TRASHED, VISIBILITY_CHANGED,
    };
    use comments_core::{
        CommentBlock, CommentRun, CommentText, GuestGiver, KIND, ProjectLink, ReadingCopyLink,
        SceneLink, Submission, SubmissionId, TrashedTold, Visibility,
    };
    use eventsourcing::{
        AccountId, Agent, AggregateContext, AggregateId, Event, EventMetadata, GuestId, Version,
    };
    use time::OffsetDateTime;

    use super::*;

    const AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn saying(text: &str) -> CommentText {
        CommentText::new(vec![CommentBlock::Paragraph(vec![CommentRun::Text {
            text: text.to_owned(),
            emphasis: false,
            strong: false,
            link: None,
        }])])
        .expect("a plain comment is fine")
    }

    fn on_the_harbour() -> About {
        About::ReadingCopy {
            reading_copy: ReadingCopyLink::from("copy_loom"),
            place: ReadingCopyPlace::Scene(SceneLink::from("scene_harbour")),
        }
    }

    fn recorded(event: CommentEvent) -> Recorded<CommentEvent> {
        Recorded {
            metadata: EventMetadata {
                aggregate: AggregateId::from("comment_1"),
                kind: KIND,
                version: Version::of(1),
                agent: Agent::Account(AccountId::from("account_ada")),
                occurred_at: AT,
                is_snapshot: event.is_snapshot(),
                context: AggregateContext::default(),
            },
            event,
        }
    }

    fn published(event: CommentEvent) -> Message {
        message_for(&recorded(event)).expect("this event should be published")
    }

    fn everything_worth_publishing() -> Vec<(CommentEvent, &'static str)> {
        vec![
            (
                CommentEvent::Drafted {
                    project: ProjectLink::from("project_loom"),
                    about: on_the_harbour(),
                    visibility: Visibility::Members,
                    text: saying("Slow."),
                },
                DRAFTED,
            ),
            (CommentEvent::Reworded(saying("Too slow.")), REWORDED),
            (CommentEvent::Submitted { submission: None }, SUBMITTED),
            (
                CommentEvent::VisibilityChanged(Visibility::Private),
                VISIBILITY_CHANGED,
            ),
            (CommentEvent::MarkedDone, MARKED_DONE),
            (CommentEvent::MarkedNotDone, MARKED_NOT_DONE),
            (
                CommentEvent::Trashed {
                    until: AT,
                    told: TrashedTold::default(),
                },
                TRASHED,
            ),
            (CommentEvent::Restored, RESTORED),
            (CommentEvent::Deleted, DELETED),
            (CommentEvent::Erased, ERASED),
            (
                CommentEvent::Mentioned {
                    readers: vec![MentionedReader::Account(AccountId::from("account_bea"))],
                    quote: Quote::default(),
                },
                MENTIONED,
            ),
        ]
    }

    #[test]
    fn whom_a_piece_mentions_is_told_apart_as_accounts_outside_or_not_and_guests() {
        // given: a piece newly mentioning bea and marta, accounts, marta outside the project, and priya, a guest
        let mentioning = CommentEvent::Mentioned {
            readers: vec![
                MentionedReader::Account(AccountId::from("account_bea")),
                MentionedReader::AccountAsGuest {
                    account: AccountId::from("account_marta"),
                    subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                },
                MentionedReader::Guest(GuestId::from("guest_priya")),
            ],
            quote: Quote {
                passage: Some("The fishing boats.".to_owned()),
                said: vec![
                    Quoted::Mention(Mentioned::Account(AccountId::from("account_bea"))),
                    Quoted::Text(" and ".to_owned()),
                    Quoted::Mention(Mentioned::Guest(GuestId::from("guest_priya"))),
                ],
            },
        };

        // when: it is published
        let told = eventpublishing::published_in::<CommentEventDTO>(&published(mentioning))
            .expect("what we wrote must be readable");

        // then: bea and marta are told among the accounts, marta again as a guest with the copy, and priya among the guests
        // and: the quote, each mention by its id
        assert_eq!(
            told.event.body,
            CommentEventDTO::Mentioned {
                accounts: vec!["account_bea".to_owned(), "account_marta".to_owned()],
                guests: vec!["guest_priya".to_owned()],
                accounts_as_guests: vec![AccountAsGuestDTO {
                    account: "account_marta".to_owned(),
                    subject: SharedSubjectDTO::ReadingCopy("copy_loom".to_owned()),
                }],
                quote: Some(QuoteDTO {
                    passage: Some("The fishing boats.".to_owned()),
                    said: vec![
                        QuotedDTO::Account("account_bea".to_owned()),
                        QuotedDTO::Text(" and ".to_owned()),
                        QuotedDTO::Guest("guest_priya".to_owned()),
                    ],
                }),
            }
        );
    }

    #[test]
    fn a_submission_tells_its_watchers_each_by_what_they_are_and_a_guest_who_gave_it() {
        // given: a piece submitted by a guest going by Priya, in a submission of one comment for the members and two for the readers,
        // telling ada, and marta in the copy shared with her
        let submitting = CommentEvent::Submitted {
            submission: Some(Submission {
                id: SubmissionId::generate(OffsetDateTime::UNIX_EPOCH),
                subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                comments: 1,
                watchers: vec![
                    Watcher::Account(AccountId::from("account_ada")),
                    Watcher::AccountAsGuest {
                        account: AccountId::from("account_marta"),
                        subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
                    },
                ],
                by_a_guest: Some(GuestGiver {
                    name: Some("Priya".to_owned()),
                }),
            }),
        };

        // when: it is published
        let message = published(submitting);

        // then: each watcher goes out as an account, by its id, marta with the copy shared with her
        assert_eq!(
            message.payload["event"]["submission"]["watchers"],
            serde_json::json!([
                { "account": "account_ada" },
                { "account": "account_marta", "as_guest_in": { "kind": "reading-copy", "id": "copy_loom" } },
            ])
        );
        // and: it reads back as the same watchers, and the guest who gave it by her name
        let told = eventpublishing::published_in::<CommentEventDTO>(&message)
            .expect("what we wrote must be readable");
        let CommentEventDTO::Submitted {
            submission: Some(submission),
        } = told.event.body
        else {
            panic!("a submission is told");
        };
        assert_eq!(
            submission.watchers,
            [
                WatcherDTO::Account {
                    account: "account_ada".to_owned(),
                    as_guest_in: None,
                },
                WatcherDTO::Account {
                    account: "account_marta".to_owned(),
                    as_guest_in: Some(SharedSubjectDTO::ReadingCopy("copy_loom".to_owned())),
                },
            ]
        );
        assert_eq!(
            submission.by_a_guest,
            Some(GuestGiverDTO {
                name: Some("Priya".to_owned())
            })
        );
    }

    #[test]
    fn every_event_lands_on_the_routing_key_the_contract_declares() {
        // expect: every event lands on the key its contract declares, and the subscription to all of them covers it
        assert_eq!(eventpublishing::everything_from(KIND), EVERY_COMMENT);
        for (event, declared) in everything_worth_publishing() {
            assert_eq!(
                eventpublishing::routing_for(KIND, event.name()).to_string(),
                declared,
                "the key the library derives and the key subscribers bind to must not drift"
            );
            assert_eq!(published(event).routing.to_string(), declared);
        }
    }

    #[test]
    fn the_name_on_the_wire_is_the_name_of_the_event() {
        // expect: every message is named as its event
        for (event, _) in everything_worth_publishing() {
            let expected = event.name().as_str().to_owned();

            assert_eq!(
                published(event).payload["event"]["name"],
                expected,
                "the contract's serde tags and the aggregate's event names must not drift apart"
            );
        }
    }

    #[test]
    fn a_draft_tells_what_it_is_about_and_no_message_tells_what_it_says() {
        // when: every event is published
        for (event, _) in everything_worth_publishing() {
            let message = published(event);

            // then: no message carries the words of the comment
            let written = message.payload.to_string();
            assert!(!written.contains("Slow."), "{written}");
            assert!(!written.contains("Too slow."), "{written}");
        }

        // when: a draft is published
        let told = eventpublishing::published_in::<CommentEventDTO>(&published(
            everything_worth_publishing().remove(0).0,
        ))
        .expect("what we wrote must be readable");

        // then: it says what it is about
        assert_eq!(
            told.event.body,
            CommentEventDTO::Drafted {
                about: AboutDTO::ReadingCopy {
                    reading_copy: "copy_loom".to_owned(),
                    place: ReadingCopyPlaceDTO::Scene {
                        scene: "scene_harbour".to_owned(),
                    },
                },
            }
        );
    }

    #[test]
    fn a_snapshot_is_not_published_at_all() {
        // given: a snapshot of a piece
        let snapshot = CommentEvent::Snapshotted {
            project: ProjectLink::from("project_loom"),
            about: Some(on_the_harbour()),
            visibility: Visibility::Members,
            text: Some(saying("Slow.")),
            written_by: Agent::Local,
            written_at: AT,
            submitted_at: None,
            edited: false,
            done: false,
            deleted: false,
            erased: false,
            trashed_until: None,
        };

        // then: it makes no message
        assert!(
            message_for(&recorded(snapshot)).is_none(),
            "collapsing the log is our own housekeeping and no subscriber's business"
        );
    }
}
