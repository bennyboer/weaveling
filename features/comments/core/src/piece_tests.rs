use context::PROJECT;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, EventMetadata, Version,
};
use time::{Duration, OffsetDateTime};

use std::sync::LazyLock;

use crate::about::{About, ReadingCopyPlace, Subject};
use crate::block_path::BlockPath;
use crate::comment::{CommentBlock, CommentRun, CommentText, Mentioned};
use crate::id::{CommentId, SubmissionId};
use crate::link::{ProjectLink, ReadingCopyLink, SceneLink};
use crate::piece::*;
use crate::quote::{Quote, Quoted};

const DRAFTED_AT: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

fn ada() -> Agent {
    Agent::Account(AccountId::from("account_ada"))
}

fn bea() -> Agent {
    Agent::Account(AccountId::from("account_bea"))
}

fn saying(text: &str) -> CommentText {
    CommentText::new(vec![CommentBlock::Paragraph(vec![CommentRun::Text {
        text: text.to_owned(),
        emphasis: false,
        strong: false,
        link: None,
    }])])
    .expect("a plain comment is fine")
}

fn in_the_copy(place: ReadingCopyPlace) -> About {
    About::ReadingCopy {
        reading_copy: ReadingCopyLink::from("copy_loom"),
        place,
    }
}

fn a_passage(quote: &str) -> About {
    in_the_copy(ReadingCopyPlace::Passage {
        scene: SceneLink::from("scene_harbour"),
        block_path: BlockPath::new(vec![0]),
        from: 4,
        to: 9,
        quote: quote.to_owned(),
    })
}

/// Stamped as ada's, at a time so many minutes after the draft.
fn stamped(version: u64, minutes: i64) -> EventMetadata {
    EventMetadata {
        aggregate: AggregateId::from("comment_1"),
        kind: KIND,
        version: Version::of(version),
        agent: ada(),
        occurred_at: DRAFTED_AT + Duration::minutes(minutes),
        is_snapshot: false,
        context: AggregateContext::default(),
    }
}

fn a_drafting(about: About) -> CommentCommand {
    CommentCommand::Draft {
        project: ProjectLink::from("project_loom"),
        about,
        visibility: Visibility::Members,
        text: saying("Which boats?"),
    }
}

/// Ada's draft on a passage.
fn a_draft() -> Comment {
    let events =
        Comment::begin(a_drafting(a_passage("boats")), &ada()).expect("drafting should succeed");
    let (first, rest) = events.split_first().expect("at least one event");
    let mut drafted = Comment::from_first(first, &stamped(1, 0)).expect("the first event makes it");
    for event in rest {
        drafted.apply(event, &stamped(2, 0));
    }

    drafted
}

/// What a piece becomes once the agent's command is decided and its events applied, an hour after the draft.
fn decided(
    comment: &Comment,
    command: CommentCommand,
    by: &Agent,
) -> Result<Comment, CommentRefused> {
    let events = comment.decide(command, by)?;
    let mut changed = comment.clone();
    for event in &events {
        changed.apply(event, &stamped(2, 60));
    }

    Ok(changed)
}

/// Ada's draft, submitted.
fn given() -> Comment {
    decided(
        &a_draft(),
        CommentCommand::Submit {
            mentioned_as_guests: None,
            submission: crate::piece_tests::a_submission(),
        },
        &ada(),
    )
    .expect("submitting should succeed")
}

#[test]
fn a_draft_belongs_to_its_writer_about_a_place_in_a_project() {
    // when: ada drafts a comment on a passage
    let drafted = a_draft();

    // then: it is a draft, ada's, about the passage, saying what ada wrote, when ada wrote it
    assert!(drafted.is_draft());
    assert_eq!(drafted.written_by(), &ada());
    assert_eq!(drafted.written_at(), DRAFTED_AT);
    assert_eq!(drafted.about(), Some(&a_passage("boats")));
    assert_eq!(drafted.text(), Some(&saying("Which boats?")));
    // and: not done, not edited, and it tells its project
    assert!(!drafted.is_done());
    assert!(!drafted.is_edited());
    assert_eq!(drafted.context().get(PROJECT), Some("project_loom"));
}

#[test]
fn a_passage_holding_nothing_is_not_drafted_on() {
    // when: a passage quoting nothing is drafted on
    let refused = Comment::begin(a_drafting(a_passage("  ")), &ada());

    // then: it is refused
    assert_eq!(refused, Err(CommentRefused::PassageEmpty));
}

#[test]
fn nothing_happens_to_comments_before_it_is_drafted() {
    // expect: anything but a draft is refused before there is one
    for command in [
        CommentCommand::Reword {
            text: saying("Hm."),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        CommentCommand::Submit {
            mentioned_as_guests: None,
            submission: crate::piece_tests::a_submission(),
        },
        CommentCommand::MarkDone,
        CommentCommand::MarkNotDone,
        CommentCommand::Delete(Deleter::Writer),
        CommentCommand::Delete(Deleter::Owner),
    ] {
        assert_eq!(
            Comment::begin(command.clone(), &ada()),
            Err(CommentRefused::NotDraftedYet),
            "{command:?}"
        );
    }
}

#[test]
fn a_draft_is_drafted_once() {
    // when: a draft is drafted again
    let refused = a_draft().decide(a_drafting(a_passage("boats")), &ada());

    // then: it is refused
    assert_eq!(refused, Err(CommentRefused::AlreadyDrafted));
}

#[test]
fn a_draft_reworded_is_not_edited_but_comments_given_and_reworded_is() {
    // when: ada rewords the draft
    let reworded = decided(
        &a_draft(),
        CommentCommand::Reword {
            text: saying("Which ships?"),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    )
    .expect("rewording should succeed");
    // then: it says the new words, and is not edited, as nobody saw the old ones
    assert_eq!(reworded.text(), Some(&saying("Which ships?")));
    assert!(!reworded.is_edited());

    // when: ada rewords what ada gave
    let edited = decided(
        &given(),
        CommentCommand::Reword {
            text: saying("Which ships?"),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    )
    .expect("rewording should succeed");
    // then: it says the new words, and is edited
    assert_eq!(edited.text(), Some(&saying("Which ships?")));
    assert!(edited.is_edited());
}

#[test]
fn the_same_words_again_change_nothing() {
    // when: ada rewords what ada gave with the same words
    let events = given()
        .decide(
            CommentCommand::Reword {
                text: saying("Which boats?"),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            &ada(),
        )
        .expect("rewording should succeed");

    // then: nothing happens, and it is not edited
    assert!(events.is_empty());
}

#[test]
fn submitting_gives_the_comments_when_it_is_submitted_and_twice_changes_nothing() {
    // when: ada submits the draft
    let submitted = given();

    // then: it is no draft anymore, submitted an hour after it was written
    assert!(!submitted.is_draft());
    assert_eq!(
        submitted.submitted_at(),
        Some(DRAFTED_AT + Duration::hours(1))
    );

    // when: ada submits it again
    let again = submitted
        .decide(
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            &ada(),
        )
        .expect("submitting again should succeed");
    // then: nothing happens
    assert!(again.is_empty());
}

#[test]
fn only_its_writer_rewords_submits_or_deletes_a_piece() {
    // expect: bea may not reword, submit or delete ada's draft or what ada gave
    for comments in [a_draft(), given()] {
        for command in [
            CommentCommand::Reword {
                text: saying("Mine now."),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            CommentCommand::Delete(Deleter::Writer),
        ] {
            assert_eq!(
                comments.decide(command.clone(), &bea()),
                Err(CommentRefused::NotYours),
                "{command:?} on a draft: {}",
                comments.is_draft()
            );
        }
    }
}

#[test]
fn comments_given_is_marked_done_and_not_done_again_by_anyone_the_service_lets_in() {
    // when: bea marks ada's comments done
    let done =
        decided(&given(), CommentCommand::MarkDone, &bea()).expect("marking done should succeed");
    // then: it is done
    assert!(done.is_done());
    // and: marking it done again changes nothing
    assert!(
        done.decide(CommentCommand::MarkDone, &bea())
            .expect("marking done again should succeed")
            .is_empty()
    );

    // when: it is marked not done
    let not_done = decided(&done, CommentCommand::MarkNotDone, &bea())
        .expect("marking not done should succeed");
    // then: it is pending again
    assert!(!not_done.is_done());
    // and: marking it not done again changes nothing
    assert!(
        not_done
            .decide(CommentCommand::MarkNotDone, &bea())
            .expect("marking not done again should succeed")
            .is_empty()
    );
}

#[test]
fn a_draft_is_not_marked_done_nor_not_done() {
    // expect: a draft is not worked through, not even by its writer
    for command in [CommentCommand::MarkDone, CommentCommand::MarkNotDone] {
        assert_eq!(
            a_draft().decide(command.clone(), &ada()),
            Err(CommentRefused::NotSubmitted),
            "{command:?}"
        );
    }
}

/// The piece replied to, one and the same each time it is named.
static THE_ROOT: LazyLock<CommentId> =
    LazyLock::new(|| CommentId::generate(time::OffsetDateTime::UNIX_EPOCH));

fn the_root() -> CommentId {
    *THE_ROOT
}

/// Bea's reply to the root, given on it.
fn a_reply() -> Comment {
    let events = Comment::begin(
        CommentCommand::Reply {
            project: ProjectLink::from("project_loom"),
            to: the_root(),
            visibility: Visibility::Members,
            text: saying("The fishing boats."),
            mentioned_as_guests: None,
            thread_passage: None,
            submission: crate::piece_tests::a_submission(),
        },
        &bea(),
    )
    .expect("replying should succeed");
    let (first, rest) = events.split_first().expect("at least one event");
    let by_bea = |version| EventMetadata {
        agent: bea(),
        ..stamped(version, 0)
    };
    let mut replied = Comment::from_first(first, &by_bea(1)).expect("the first event makes it");
    for event in rest {
        replied.apply(event, &by_bea(2));
    }

    replied
}

#[test]
fn a_reply_is_sent_at_once_given_on_the_piece_it_replies_to() {
    // when: bea replies to the root
    let replied = a_reply();

    // then: it is no draft, sent when it was written
    assert!(!replied.is_draft());
    assert_eq!(replied.submitted_at(), Some(DRAFTED_AT));
    // and: it replies to the root, given on it, and is in no place of its own
    let about = replied.about().expect("it is about something");
    assert!(replied.is_reply());
    assert_eq!(about.replying_to(), Some(&the_root()));
    assert_eq!(about.subject(), Subject::Comment(the_root()));
    assert!(about.subject().is_comment());
    assert_eq!(about.in_scene(), None);
    assert_eq!(about.on_section(), None);
    // and: a comment given is no reply
    assert!(!given().is_reply());
}

#[test]
fn a_reply_is_never_marked_done_nor_not_done() {
    // expect: marking a reply is refused, as being done stays with its root
    for command in [CommentCommand::MarkDone, CommentCommand::MarkNotDone] {
        assert_eq!(
            a_reply().decide(command.clone(), &ada()),
            Err(CommentRefused::ReplyNotMarked),
            "{command:?}"
        );
    }
}

#[test]
fn a_reply_is_never_drafted_and_changed_by_its_writer_alone() {
    // expect: a draft about a comment is refused, as replies are sent at once
    assert_eq!(
        Comment::begin(
            a_drafting(About::Comment {
                comment: the_root()
            }),
            &bea(),
        ),
        Err(CommentRefused::RepliesSentAtOnce)
    );
    // and: ada may not reword bea's reply
    assert_eq!(
        a_reply().decide(
            CommentCommand::Reword {
                text: saying("Not mine."),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            &ada()
        ),
        Err(CommentRefused::NotYours)
    );
    // and: bea rewords it, marked edited, as it was sent
    let reworded = decided(
        &a_reply(),
        CommentCommand::Reword {
            text: saying("The fishing boats, at dawn."),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &bea(),
    )
    .expect("rewording should succeed");
    assert!(reworded.is_edited());
}

#[test]
fn a_deleted_piece_accepts_nothing() {
    // given: ada's comments, deleted by ada
    let deleted = decided(&given(), CommentCommand::Delete(Deleter::Writer), &ada())
        .expect("deleting should succeed");
    assert!(deleted.is_deleted());
    // and: it has ended, for its events to be forgotten in time
    assert!(deleted.has_ended());

    // expect: nothing else happens to it
    for command in [
        CommentCommand::Reword {
            text: saying("Again."),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        CommentCommand::Submit {
            mentioned_as_guests: None,
            submission: crate::piece_tests::a_submission(),
        },
        CommentCommand::MarkDone,
        CommentCommand::MarkNotDone,
        CommentCommand::Delete(Deleter::Writer),
        CommentCommand::Delete(Deleter::Owner),
        a_drafting(a_passage("boats")),
    ] {
        assert_eq!(
            deleted.decide(command.clone(), &ada()),
            Err(CommentRefused::Deleted),
            "{command:?}"
        );
    }
}

#[test]
fn a_snapshot_holds_the_whole_piece() {
    // given: ada's comments, reworded after it was given and marked done
    let reworded = decided(
        &given(),
        CommentCommand::Reword {
            text: saying("Which ships?"),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    )
    .expect("rewording should succeed");
    let done =
        decided(&reworded, CommentCommand::MarkDone, &bea()).expect("marking done should succeed");

    // when: it is snapshotted and grown again from the snapshot
    let grown =
        Comment::from_first(&done.snapshot(), &stamped(9, 120)).expect("a snapshot makes it");

    // then: it is the same piece
    assert_eq!(grown, done);
}

#[test]
fn an_owner_deletes_the_comments_given_by_anyone_but_no_draft() {
    // when: bea, found by the service to own the project, deletes what ada gave
    let deleted = decided(&given(), CommentCommand::Delete(Deleter::Owner), &bea())
        .expect("deleting as an owner should succeed");
    // then: it is deleted
    assert!(deleted.is_deleted());

    // when: bea deletes ada's draft as an owner
    let refused = a_draft().decide(CommentCommand::Delete(Deleter::Owner), &bea());
    // then: it is refused, as a draft is not there for anyone but its writer
    assert_eq!(refused, Err(CommentRefused::NotSubmitted));
}

#[test]
fn a_deleted_piece_holds_its_words_no_more_nor_does_its_snapshot() {
    // when: ada deletes what ada gave
    let deleted = decided(&given(), CommentCommand::Delete(Deleter::Writer), &ada())
        .expect("deleting should succeed");

    // then: it holds neither what it was about nor what it said
    assert_eq!(deleted.about(), None);
    assert_eq!(deleted.text(), None);
    // and: its snapshot holds none of it either, only whose and in which project it was
    match deleted.snapshot() {
        CommentEvent::Snapshotted {
            project,
            about,
            text: comment,
            written_by,
            deleted,
            ..
        } => {
            assert_eq!(project, ProjectLink::from("project_loom"));
            assert_eq!((about, comment), (None, None));
            assert_eq!(written_by, ada());
            assert!(deleted);
        }
        other => panic!("a snapshot was expected, not {other:?}"),
    }
}

#[test]
fn the_system_deletes_drafts_and_comments_given_alike() {
    // expect: the system deletes ada's draft and what ada gave, as their copy goes
    for comments in [a_draft(), given()] {
        let deleted = decided(
            &comments,
            CommentCommand::Delete(Deleter::System),
            &Agent::System,
        )
        .expect("deleting as the system should succeed");
        assert!(deleted.is_deleted(), "a draft: {}", comments.is_draft());
    }
}

#[test]
fn the_drafts_sweep_deletes_a_draft_but_no_piece_submitted() {
    // when: the sweep of drafts deletes ada's draft
    let deleted = decided(
        &a_draft(),
        CommentCommand::Delete(Deleter::DraftSweep),
        &Agent::System,
    )
    .expect("dropping a draft should succeed");
    // then: it is deleted
    assert!(deleted.is_deleted());

    // when: it deletes what ada submitted meanwhile
    let refused = given().decide(CommentCommand::Delete(Deleter::DraftSweep), &Agent::System);
    // then: it is refused, as a submission is no draft to drop
    assert_eq!(refused, Err(CommentRefused::NoLongerADraft));
}

/// A piece given, erased by the system as its writer left, asking for their comments to go.
fn erased(comment: &Comment) -> Comment {
    decided(comment, CommentCommand::Erase, &Agent::System).expect("erasing should succeed")
}

#[test]
fn comments_erased_keeps_its_place_without_its_words_or_its_writer() {
    // when: what ada gave is erased
    let erased = erased(&given());

    // then: it is about the same passage, but says nothing and names nobody
    assert!(erased.is_erased());
    assert!(!erased.is_deleted());
    assert_eq!(erased.about(), Some(&a_passage("boats")));
    assert_eq!(erased.text(), None);
    assert_eq!(erased.written_by(), &Agent::System);
    // and: it is still given, when it was
    assert_eq!(erased.submitted_at(), given().submitted_at());
}

#[test]
fn the_snapshot_of_an_erased_piece_holds_its_place_alone_and_grows_it_again() {
    // given: what ada gave, erased
    let erased = erased(&given());

    // when: it is snapshotted
    let snapshot = erased.snapshot();

    // then: the snapshot holds where it is, but no words and no writer
    match &snapshot {
        CommentEvent::Snapshotted {
            about,
            text: comment,
            written_by,
            deleted,
            erased,
            ..
        } => {
            assert_eq!(about, &Some(a_passage("boats")));
            assert_eq!(comment, &None);
            assert_eq!(written_by, &Agent::System);
            assert!(*erased);
            assert!(!*deleted);
        }
        other => panic!("a snapshot was expected, not {other:?}"),
    }
    // and: grown again from it, it is the same piece
    let grown = Comment::from_first(&snapshot, &stamped(9, 120)).expect("a snapshot makes it");
    assert_eq!(grown, erased);
}

#[test]
fn a_reply_erased_stays_on_its_root() {
    // when: bea's reply is erased
    let erased = erased(&a_reply());

    // then: it still replies to its root, saying nothing
    assert_eq!(
        erased.about().and_then(About::replying_to),
        Some(&the_root())
    );
    assert_eq!(erased.text(), None);
}

#[test]
fn a_draft_is_dropped_rather_than_erased_and_erasing_again_changes_nothing() {
    // when: ada's draft is to be erased
    let refused = a_draft().decide(CommentCommand::Erase, &Agent::System);
    // then: it is refused, as a draft is dropped instead
    assert_eq!(refused, Err(CommentRefused::NotSubmitted));

    // when: what ada gave is erased again
    let again = erased(&given()).decide(CommentCommand::Erase, &Agent::System);
    // then: nothing happens
    assert_eq!(again, Ok(vec![]));
}

#[test]
fn an_erased_piece_has_no_writer_left_to_change_or_delete_it_but_is_still_worked_through() {
    // given: what ada gave, erased
    let erased = erased(&given());

    // expect: nobody rewords, submits or deletes it as its writer, not ada, not the system
    for by in [ada(), Agent::System] {
        for command in [
            CommentCommand::Reword {
                text: saying("Again."),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            CommentCommand::Delete(Deleter::Writer),
        ] {
            assert_eq!(
                erased.decide(command.clone(), &by),
                Err(CommentRefused::Erased),
                "{command:?} by {by:?}"
            );
        }
    }
    // and: it is still marked done, and deleted by an owner or the system
    assert!(
        decided(&erased, CommentCommand::MarkDone, &bea())
            .expect("marking done should succeed")
            .is_done()
    );
    for (deleter, by) in [(Deleter::Owner, bea()), (Deleter::System, Agent::System)] {
        assert!(
            decided(&erased, CommentCommand::Delete(deleter), &by)
                .expect("deleting should succeed")
                .is_deleted()
        );
    }
}

/// A comment mentioning each account given, in that order, then saying a few words.
fn mentioning(accounts: &[&str]) -> CommentText {
    let mut runs: Vec<CommentRun> = accounts
        .iter()
        .map(|account| CommentRun::Mention {
            who: Mentioned::Account(AccountId::from(*account)),
        })
        .collect();
    runs.push(CommentRun::Text {
        text: " look here.".to_owned(),
        emphasis: false,
        strong: false,
        link: None,
    });

    CommentText::new(vec![CommentBlock::Paragraph(runs)])
        .expect("a comment mentioning people is fine")
}

fn readers(accounts: &[&str]) -> Vec<MentionedReader> {
    accounts
        .iter()
        .map(|account| MentionedReader::Account(AccountId::from(*account)))
        .collect()
}

/// Whom the last of the events tells of being mentioned; nobody where it tells of no mention.
fn readers_told(events: &[CommentEvent]) -> Vec<MentionedReader> {
    match events.last() {
        Some(CommentEvent::Mentioned { readers, .. }) => readers.clone(),
        _ => Vec::new(),
    }
}

/// What the last of the events quotes; nothing where it tells of no mention.
fn quote_told(events: &[CommentEvent]) -> Option<Quote> {
    match events.last() {
        Some(CommentEvent::Mentioned { quote, .. }) => Some(quote.clone()),
        _ => None,
    }
}

fn bea_mentioned_saying_look_here() -> Vec<Quoted> {
    vec![
        Quoted::Mention(Mentioned::Account(AccountId::from("account_bea"))),
        Quoted::Text(" look here.".to_owned()),
    ]
}

#[test]
fn a_draft_tells_of_nobody_it_mentions_until_it_is_submitted_and_never_of_its_writer() {
    // given: ada's draft, changed to mention bea and herself
    let changing = a_draft().decide(
        CommentCommand::Reword {
            text: mentioning(&["account_bea", "account_ada"]),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    );

    // then: the change tells of nobody, a draft being only hers to see
    let changing = changing.expect("changing should succeed");
    assert_eq!(changing.len(), 1);
    assert!(matches!(changing[0], CommentEvent::Reworded(_)));

    // when: it is submitted
    let changed = decided(
        &a_draft(),
        CommentCommand::Reword {
            text: mentioning(&["account_bea", "account_ada"]),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    )
    .expect("changing should succeed");
    let submitting = changed
        .decide(
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            &ada(),
        )
        .expect("submitting should succeed");

    // then: it tells of bea, not of ada who wrote it
    assert_eq!(
        submitting.first(),
        Some(&CommentEvent::Submitted {
            submission: Some(crate::piece_tests::a_submission())
        })
    );
    assert_eq!(readers_told(&submitting), readers(&["account_bea"]));
}

#[test]
fn comments_given_and_changed_tells_only_of_whom_the_change_mentions_anew() {
    // when: ada's comments given are changed to mention bea
    let first = given()
        .decide(
            CommentCommand::Reword {
                text: mentioning(&["account_bea"]),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            &ada(),
        )
        .expect("changing should succeed");
    // then: it tells of bea
    assert_eq!(readers_told(&first), readers(&["account_bea"]));
    // and: it quotes the comment as it is now, on the passage it is about
    assert_eq!(
        quote_told(&first),
        Some(Quote {
            passage: Some("boats".to_owned()),
            said: bea_mentioned_saying_look_here(),
        })
    );

    // when: it is changed again to mention bea and otto
    let mentioning_bea = decided(
        &given(),
        CommentCommand::Reword {
            text: mentioning(&["account_bea"]),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    )
    .expect("changing should succeed");
    let second = mentioning_bea
        .decide(
            CommentCommand::Reword {
                text: mentioning(&["account_bea", "account_otto"]),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            &ada(),
        )
        .expect("changing should succeed");

    // then: it tells of otto alone
    assert_eq!(readers_told(&second), readers(&["account_otto"]));
}

#[test]
fn a_reply_tells_of_whom_it_mentions_at_once_and_never_of_its_writer() {
    // when: bea replies to the root, mentioning otto and herself
    let replying = Comment::begin(
        CommentCommand::Reply {
            project: ProjectLink::from("project_loom"),
            to: the_root(),
            visibility: Visibility::Members,
            text: mentioning(&["account_otto", "account_bea"]),
            mentioned_as_guests: None,
            thread_passage: None,
            submission: crate::piece_tests::a_submission(),
        },
        &bea(),
    )
    .expect("replying should succeed");

    // then: sent at once, it tells of otto
    assert_eq!(readers_told(&replying), readers(&["account_otto"]));
}

/// Ada's draft for herself alone on a passage, mentioning bea.
fn a_draft_for_ada_alone() -> Comment {
    let events = Comment::begin(
        CommentCommand::Draft {
            project: ProjectLink::from("project_loom"),
            about: a_passage("boats"),
            visibility: Visibility::Private,
            text: mentioning(&["account_bea"]),
        },
        &ada(),
    )
    .expect("drafting should succeed");
    let (first, rest) = events.split_first().expect("at least one event");
    let mut drafted = Comment::from_first(first, &stamped(1, 0)).expect("the first event makes it");
    for event in rest {
        drafted.apply(event, &stamped(2, 0));
    }

    drafted
}

#[test]
fn a_comment_for_its_writer_alone_is_submitted_in_no_submission_and_tells_nobody_it_mentions() {
    // when: ada submits her draft for herself alone, which mentions bea
    let submitting = a_draft_for_ada_alone()
        .decide(
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            &ada(),
        )
        .expect("submitting should succeed");

    // then: it is submitted in no submission, and bea is not told
    assert_eq!(submitting, [CommentEvent::Submitted { submission: None }]);
}

#[test]
fn a_comment_for_its_writer_alone_reworded_tells_nobody_it_newly_mentions() {
    // given: ada's comment for herself alone, submitted
    let given = decided(
        &a_draft_for_ada_alone(),
        CommentCommand::Submit {
            mentioned_as_guests: None,
            submission: crate::piece_tests::a_submission(),
        },
        &ada(),
    )
    .expect("submitting should succeed");

    // when: she rewords it, mentioning otto too
    let rewording = given
        .decide(
            CommentCommand::Reword {
                text: mentioning(&["account_bea", "account_otto"]),
                mentioned_as_guests: None,
                thread_passage: None,
            },
            &ada(),
        )
        .expect("rewording should succeed");

    // then: otto is not told
    assert_eq!(readers_told(&rewording), Vec::new());
}

#[test]
fn a_reply_for_its_writer_alone_is_sent_in_no_submission_and_tells_nobody_it_mentions() {
    // when: ada replies for herself alone, mentioning otto
    let replying = Comment::begin(
        CommentCommand::Reply {
            project: ProjectLink::from("project_loom"),
            to: the_root(),
            visibility: Visibility::Private,
            text: mentioning(&["account_otto"]),
            mentioned_as_guests: None,
            thread_passage: None,
            submission: crate::piece_tests::a_submission(),
        },
        &ada(),
    )
    .expect("replying should succeed");

    // then: it is sent in no submission, and otto is not told
    assert_eq!(
        replying.last(),
        Some(&CommentEvent::Submitted { submission: None })
    );
}

#[test]
fn a_reply_tells_of_whom_it_mentions_as_they_read_it_an_account_outside_the_project_as_a_guest() {
    // given: bea replying, mentioning otto, herself and marta, of whom marta and bea were found outside the project
    let mentioned_as_guests = MentionedAsGuests {
        accounts: vec![
            AccountId::from("account_marta"),
            AccountId::from("account_bea"),
        ],
        subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
    };

    // when: she replies
    let replying = Comment::begin(
        CommentCommand::Reply {
            project: ProjectLink::from("project_loom"),
            to: the_root(),
            visibility: Visibility::Members,
            text: mentioning(&["account_otto", "account_bea", "account_marta"]),
            mentioned_as_guests: Some(mentioned_as_guests),
            thread_passage: None,
            submission: crate::piece_tests::a_submission(),
        },
        &bea(),
    )
    .expect("replying should succeed");

    // then: it tells of otto, and of marta as a guest, reading it in the loom's copy
    assert_eq!(
        readers_told(&replying),
        vec![
            MentionedReader::Account(AccountId::from("account_otto")),
            MentionedReader::AccountAsGuest {
                account: AccountId::from("account_marta"),
                subject: SharedSubject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            },
        ]
    );
}

#[test]
fn a_reply_quotes_what_it_says_on_the_passage_its_thread_is_on() {
    // when: ada replies to the root on the harbour passage, mentioning bea
    let replying = Comment::begin(
        CommentCommand::Reply {
            project: ProjectLink::from("project_loom"),
            to: the_root(),
            visibility: Visibility::Members,
            text: mentioning(&["account_bea"]),
            mentioned_as_guests: None,
            thread_passage: Some("The fishing boats.".to_owned()),
            submission: crate::piece_tests::a_submission(),
        },
        &ada(),
    )
    .expect("replying should succeed");

    // then: the mention quotes the reply on the passage its thread is on
    assert_eq!(
        quote_told(&replying),
        Some(Quote {
            passage: Some("The fishing boats.".to_owned()),
            said: bea_mentioned_saying_look_here(),
        })
    );
}

#[test]
fn a_reply_reworded_quotes_the_passage_its_thread_is_on() {
    // when: bea's reply is reworded to mention otto, its thread on the harbour passage
    let rewording = a_reply()
        .decide(
            CommentCommand::Reword {
                text: mentioning(&["account_otto"]),
                mentioned_as_guests: None,
                thread_passage: Some("The fishing boats.".to_owned()),
            },
            &bea(),
        )
        .expect("rewording should succeed");

    // then: the mention quotes the passage its thread is on
    assert_eq!(
        quote_told(&rewording).and_then(|quote| quote.passage),
        Some("The fishing boats.".to_owned())
    );
}

/// A submission of one comment, told to bea.
fn a_submission() -> Submission {
    Submission {
        id: *SUBMISSION,
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
        comments: 1,
        watchers: vec![Watcher::Account(AccountId::from("account_bea"))],
        by_a_guest: None,
    }
}

static SUBMISSION: LazyLock<SubmissionId> =
    LazyLock::new(|| SubmissionId::generate(time::OffsetDateTime::UNIX_EPOCH));

#[test]
fn a_piece_submitted_carries_its_submission() {
    // given: a draft of ada's
    let draft = a_draft();

    // when: she submits it in a submission
    let submitting = draft
        .decide(
            CommentCommand::Submit {
                mentioned_as_guests: None,
                submission: crate::piece_tests::a_submission(),
            },
            &ada(),
        )
        .expect("submitting her own draft is taken");

    // then: it is submitted in that submission
    assert_eq!(
        submitting,
        vec![CommentEvent::Submitted {
            submission: Some(crate::piece_tests::a_submission())
        }]
    );
}

/// Who is to see a piece from now on, as its writer changes it on the piece itself.
fn seen_by(to: Visibility) -> CommentCommand {
    CommentCommand::ChangeVisibility {
        to,
        as_its_thread: false,
        mentioned_as_guests: None,
        thread_passage: None,
    }
}

#[test]
fn a_comment_widened_from_its_writer_alone_tells_whoever_it_mentions_as_if_it_were_new() {
    // given: ada's comment for herself alone, mentioning bea, submitted
    let given = decided(
        &a_draft_for_ada_alone(),
        CommentCommand::Submit {
            mentioned_as_guests: None,
            submission: crate::piece_tests::a_submission(),
        },
        &ada(),
    )
    .expect("submitting should succeed");

    // when: she widens it to the members
    let widening = given
        .decide(seen_by(Visibility::Members), &ada())
        .expect("widening should succeed");

    // then: it is seen by the members, and bea is told
    assert_eq!(
        widening.first(),
        Some(&CommentEvent::VisibilityChanged(Visibility::Members))
    );
    assert_eq!(readers_told(&widening), readers(&["account_bea"]));
}

#[test]
fn a_comment_narrowed_or_widened_among_others_tells_nobody_and_the_same_again_changes_nothing() {
    // given: ada's comment for the members, submitted
    let given = given();

    // when: she narrows it to herself alone, widens it to the readers, and keeps it for the members
    let narrowing = given
        .decide(seen_by(Visibility::Private), &ada())
        .expect("narrowing should succeed");
    let widening = given
        .decide(seen_by(Visibility::Readers), &ada())
        .expect("widening should succeed");
    let kept = given
        .decide(seen_by(Visibility::Members), &ada())
        .expect("keeping should succeed");

    // then: each changes who sees it and tells nobody, and keeping it changes nothing
    assert_eq!(
        narrowing,
        [CommentEvent::VisibilityChanged(Visibility::Private)]
    );
    assert_eq!(
        widening,
        [CommentEvent::VisibilityChanged(Visibility::Readers)]
    );
    assert_eq!(kept, []);
    // and: once applied, it is seen so
    let narrowed =
        decided(&given, seen_by(Visibility::Private), &ada()).expect("narrowing should succeed");
    assert_eq!(narrowed.visibility(), Visibility::Private);
}

#[test]
fn only_its_writer_changes_who_sees_a_comment_and_a_reply_only_as_its_thread() {
    // when: bea changes ada's comment, and bea changes her reply on its own and as its thread
    let by_someone_else = given().decide(seen_by(Visibility::Private), &bea());
    let a_reply_alone = a_reply().decide(seen_by(Visibility::Private), &bea());
    let as_its_thread = a_reply().decide(
        CommentCommand::ChangeVisibility {
            to: Visibility::Private,
            as_its_thread: true,
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &bea(),
    );

    // then: someone else is refused, and the reply changes only as its thread
    assert_eq!(by_someone_else, Err(CommentRefused::NotYours));
    assert_eq!(a_reply_alone, Err(CommentRefused::ReplyFollowsItsThread));
    assert_eq!(
        as_its_thread,
        Ok(vec![CommentEvent::VisibilityChanged(Visibility::Private)])
    );
}

fn into_the_trash(by: Deleter) -> CommentCommand {
    CommentCommand::Trash {
        until: DRAFTED_AT + Duration::days(30),
        by,
        replies: 2,
    }
}

#[test]
fn comments_given_goes_into_the_trash_telling_what_names_it_and_comes_back_out() {
    // when: ada puts what ada gave into the trash, holding two replies
    let events = given()
        .decide(into_the_trash(Deleter::Writer), &ada())
        .expect("trashing should succeed");

    // then: it goes in until the time given, named by its words, on its copy, holding two replies
    assert_eq!(
        events,
        [CommentEvent::Trashed {
            until: DRAFTED_AT + Duration::days(30),
            told: TrashedTold {
                title: "Which boats?".to_owned(),
                reading_copy: Some(ReadingCopyLink::from("copy_loom")),
                reply: false,
                replies: 2,
                private: false,
            },
        }]
    );
    // and: once applied, it lies in the trash until then, its words kept
    let trashed = decided(&given(), into_the_trash(Deleter::Writer), &ada())
        .expect("trashing should succeed");
    assert_eq!(
        trashed.trashed_until(),
        Some(DRAFTED_AT + Duration::days(30))
    );
    assert_eq!(trashed.text(), Some(&saying("Which boats?")));

    // when: it is restored
    let restored =
        decided(&trashed, CommentCommand::Restore, &ada()).expect("restoring should succeed");

    // then: it is out of the trash, as it was
    assert!(!restored.is_trashed());
    assert_eq!(restored.text(), Some(&saying("Which boats?")));
}

#[test]
fn a_comment_in_the_trash_accepts_nothing_but_being_restored_deleted_or_erased() {
    // given: what ada gave, in the trash
    let trashed = decided(&given(), into_the_trash(Deleter::Owner), &bea())
        .expect("an owner trashes what is given");

    // when: it is marked done, reworded, and put into the trash again
    let marked = trashed.decide(CommentCommand::MarkDone, &bea());
    let reworded = trashed.decide(
        CommentCommand::Reword {
            text: saying("Hm."),
            mentioned_as_guests: None,
            thread_passage: None,
        },
        &ada(),
    );
    let again = trashed.decide(into_the_trash(Deleter::Writer), &ada());

    // then: changes are refused, and trashing again changes nothing
    assert_eq!(marked, Err(CommentRefused::Trashed));
    assert_eq!(reworded, Err(CommentRefused::Trashed));
    assert_eq!(again, Ok(vec![]));
    // and: it is deleted for good, holding nothing of the trash any more, nor its snapshot
    let deleted = decided(
        &trashed,
        CommentCommand::Delete(Deleter::System),
        &Agent::System,
    )
    .expect("deleting for good should succeed");
    assert!(deleted.is_deleted());
    assert!(!deleted.is_trashed());
    let CommentEvent::Snapshotted { trashed_until, .. } = trashed.snapshot() else {
        panic!("a snapshot is snapshotted");
    };
    assert_eq!(trashed_until, Some(DRAFTED_AT + Duration::days(30)));
}

#[test]
fn a_draft_never_goes_into_the_trash_and_only_what_is_in_it_is_restored() {
    // when: ada puts her draft into the trash, bea puts ada's comment into it as its writer, and ada restores it while it is not in it
    let draft = a_draft().decide(into_the_trash(Deleter::Writer), &ada());
    let not_beas = given().decide(into_the_trash(Deleter::Writer), &bea());
    let not_in_it = given().decide(CommentCommand::Restore, &ada());

    // then: each is refused
    assert_eq!(draft, Err(CommentRefused::DraftNotTrashed));
    assert_eq!(not_beas, Err(CommentRefused::NotYours));
    assert_eq!(not_in_it, Err(CommentRefused::NotTrashed));
}
