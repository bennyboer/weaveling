use time::OffsetDateTime;

use crate::feedback::column::listed;
use crate::feedback::model::{About, Feedback, FeedbackId, FeedbackKind, ReadingCopyPlace};
use crate::readings::reading_copies::ReadingCopyId;

fn a_piece(id: &str, kind: FeedbackKind) -> Feedback {
    Feedback {
        id: FeedbackId::from(id.to_owned()),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyId::from("copy".to_owned()),
            place: ReadingCopyPlace::Whole,
        },
        kind,
        comment: Vec::new(),
        draft: false,
        by_you: false,
        written_by: None,
        by_a_guest: false,
        written_at: OffsetDateTime::UNIX_EPOCH,
        submitted_at: Some(OffsetDateTime::UNIX_EPOCH),
        edited: false,
        done: false,
        replies: 0,
        erased: false,
    }
}

fn a_draft(id: &str, by_you: bool) -> Feedback {
    Feedback {
        draft: true,
        by_you,
        submitted_at: None,
        ..a_piece(id, FeedbackKind::Comment)
    }
}

fn named(pieces: &[Feedback]) -> Vec<String> {
    pieces.iter().map(|piece| piece.id.to_string()).collect()
}

#[test]
fn only_your_drafts_are_listed_as_drafts() {
    // given: a draft of yours, one of someone else's, and a comment submitted
    let feedback = [
        a_draft("yours", true),
        a_draft("theirs", false),
        a_piece("given", FeedbackKind::Comment),
    ];

    // expect: only yours is among the drafts
    assert_eq!(named(&listed::drafts_among(&feedback)), ["yours"]);
}

#[test]
fn comments_and_remarks_given_are_listed_apart_without_drafts() {
    // given: a comment and a remark submitted, and a draft
    let feedback = [
        a_piece("comment", FeedbackKind::Comment),
        a_piece("remark", FeedbackKind::Remark),
        a_draft("draft", true),
    ];

    // expect: each kind lists only its own pieces given
    assert_eq!(
        named(&listed::given_among(&feedback, FeedbackKind::Comment)),
        ["comment"]
    );
    assert_eq!(
        named(&listed::given_among(&feedback, FeedbackKind::Remark)),
        ["remark"]
    );
}

#[test]
fn pieces_done_and_not_done_are_told_apart() {
    // given: a piece done and one not
    let pieces = [
        Feedback {
            done: true,
            ..a_piece("done", FeedbackKind::Comment)
        },
        a_piece("open", FeedbackKind::Comment),
    ];

    // expect: each side finds only its own
    assert_eq!(named(&listed::done_among(&pieces, true)), ["done"]);
    assert_eq!(named(&listed::done_among(&pieces, false)), ["open"]);
}

#[test]
fn a_piece_from_the_server_takes_the_place_of_the_one_held_and_a_stranger_is_left_out() {
    // given: two pieces held
    let mut feedback = vec![
        a_piece("first", FeedbackKind::Comment),
        a_piece("second", FeedbackKind::Comment),
    ];

    // when: the second comes back marked done, and one never held comes along
    listed::replaced_in(
        &mut feedback,
        Feedback {
            done: true,
            ..a_piece("second", FeedbackKind::Comment)
        },
    );
    listed::replaced_in(&mut feedback, a_piece("stranger", FeedbackKind::Comment));

    // then: the second is replaced where it stood, and nothing else changed
    assert_eq!(named(&feedback), ["first", "second"]);
    assert!(feedback[1].done);
}

#[test]
fn readers_are_told_each_once_in_the_order_they_first_gave_any() {
    // given: pieces by two readers, mixed
    let pieces = [
        a_piece("ada-1", FeedbackKind::Comment),
        a_piece("bo-1", FeedbackKind::Comment),
        a_piece("ada-2", FeedbackKind::Comment),
    ];
    let writer = |piece: &Feedback| piece.id.to_string()[..2].to_owned();

    // when: the readers are told, and what one of them gave
    let readers = listed::in_order_of_first(&pieces, writer);
    let by_ada = listed::written_by(&pieces, "ad", writer);

    // then: each reader comes once, where they first gave
    assert_eq!(readers, ["ad", "bo"]);
    // and: a reader's own pieces are theirs alone, in their order
    assert_eq!(named(&by_ada), ["ada-1", "ada-2"]);
}
