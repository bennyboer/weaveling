use time::OffsetDateTime;

use crate::comments::column::listed;
use crate::comments::model::{About, Comment, CommentId, ReadingCopyPlace, Visibility};
use crate::comments::piece_shown::SeenBy;
use crate::readings::reading_copies::ReadingCopyId;

fn a_piece(id: &str, visibility: Visibility) -> Comment {
    Comment {
        id: CommentId::from(id.to_owned()),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyId::from("copy".to_owned()),
            place: ReadingCopyPlace::Whole,
        },
        visibility,
        text: Vec::new(),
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
        replied_to_by_others: false,
        in_the_trash: false,
    }
}

fn a_draft(id: &str, by_you: bool) -> Comment {
    Comment {
        draft: true,
        by_you,
        submitted_at: None,
        ..a_piece(id, Visibility::Members)
    }
}

fn named(pieces: &[Comment]) -> Vec<String> {
    pieces.iter().map(|piece| piece.id.to_string()).collect()
}

#[test]
fn only_your_drafts_are_listed_as_drafts() {
    // given: a draft of yours, one of someone else's, and a comment submitted
    let comments = [
        a_draft("yours", true),
        a_draft("theirs", false),
        a_piece("given", Visibility::Members),
    ];

    // expect: only yours is among the drafts
    assert_eq!(named(&listed::drafts_among(&comments)), ["yours"]);
}

#[test]
fn every_comment_given_is_listed_together_without_drafts() {
    // given: a comment for the members and one for the readers submitted, and a draft
    let comments = [
        a_piece("members", Visibility::Members),
        a_piece("readers", Visibility::Readers),
        a_draft("draft", true),
    ];

    // expect: both given are listed, in their order, the draft left out
    assert_eq!(named(&listed::given(&comments)), ["members", "readers"]);
}

#[test]
fn comments_given_are_listed_apart_by_who_sees_them_without_drafts() {
    // given: a comment for the members and one for the readers submitted, and a draft
    let comments = [
        a_piece("comment", Visibility::Members),
        a_piece("readers", Visibility::Readers),
        a_draft("draft", true),
    ];

    // expect: each kind lists only its own pieces given
    assert_eq!(
        named(&listed::given_among(&comments, Visibility::Members)),
        ["comment"]
    );
    assert_eq!(
        named(&listed::given_among(&comments, Visibility::Readers)),
        ["readers"]
    );
}

#[test]
fn pieces_done_and_not_done_are_told_apart() {
    // given: a piece done and one not
    let pieces = [
        Comment {
            done: true,
            ..a_piece("done", Visibility::Members)
        },
        a_piece("open", Visibility::Members),
    ];

    // expect: each side finds only its own
    assert_eq!(named(&listed::done_among(&pieces, true, false)), ["done"]);
    assert_eq!(named(&listed::done_among(&pieces, false, false)), ["open"]);
}

#[test]
fn a_guest_never_finds_a_comment_for_the_readers_done() {
    // given: a comment for the readers and one for the members, both marked done
    let pieces = [
        Comment {
            done: true,
            ..a_piece("readers", Visibility::Readers)
        },
        Comment {
            done: true,
            ..a_piece("members", Visibility::Members)
        },
    ];

    // expect: a guest finds the one for the readers still to do
    assert_eq!(named(&listed::done_among(&pieces, true, true)), ["members"]);
    assert_eq!(
        named(&listed::done_among(&pieces, false, true)),
        ["readers"]
    );
    // and: a member finds both done
    assert_eq!(
        named(&listed::done_among(&pieces, true, false)),
        ["readers", "members"]
    );
}

#[test]
fn comments_are_narrowed_to_those_seen_by_whoever_is_chosen() {
    // given: a comment for the readers, one for the members, and a guest's own
    let pieces = [
        a_piece("readers", Visibility::Readers),
        a_piece("members", Visibility::Members),
        Comment {
            by_a_guest: true,
            by_you: true,
            ..a_piece("own", Visibility::Members)
        },
    ];

    // expect: each choice keeps only those it names, and none keeps all
    assert_eq!(
        named(&listed::seen_by_among(&pieces, Some(SeenBy::TheReaders))),
        ["readers"]
    );
    assert_eq!(
        named(&listed::seen_by_among(&pieces, Some(SeenBy::TheMembers))),
        ["members"]
    );
    assert_eq!(
        named(&listed::seen_by_among(
            &pieces,
            Some(SeenBy::YouAndTheAuthors)
        )),
        ["own"]
    );
    assert_eq!(
        named(&listed::seen_by_among(&pieces, None)),
        ["readers", "members", "own"]
    );
}

#[test]
fn who_sees_a_comment_is_read_back_from_what_it_is_called() {
    // expect: each is read back from what it is called, and nothing from anything else
    for seen in [
        SeenBy::TheReaders,
        SeenBy::TheMembers,
        SeenBy::YouAndTheAuthors,
        SeenBy::OnlyMe,
    ] {
        assert_eq!(SeenBy::read(seen.called()), Some(seen));
    }
    assert_eq!(SeenBy::read(""), None);
}

#[test]
fn a_comment_names_who_sees_it() {
    // given: a comment for the readers, one for the members, one for its writer alone, and a guest's own
    let readers = a_piece("readers", Visibility::Readers);
    let members = a_piece("members", Visibility::Members);
    let private = Comment {
        by_you: true,
        ..a_piece("private", Visibility::Private)
    };
    let a_guests_own = Comment {
        by_a_guest: true,
        by_you: true,
        ..a_piece("own", Visibility::Members)
    };
    let another_guests = Comment {
        by_a_guest: true,
        ..a_piece("theirs", Visibility::Members)
    };

    // expect: each names who sees it
    assert_eq!(SeenBy::of(&readers), SeenBy::TheReaders);
    assert_eq!(SeenBy::of(&members), SeenBy::TheMembers);
    assert_eq!(SeenBy::of(&private), SeenBy::OnlyMe);
    assert_eq!(SeenBy::of(&a_guests_own), SeenBy::YouAndTheAuthors);
    // and: a member finds another guest's comment seen by the members
    assert_eq!(SeenBy::of(&another_guests), SeenBy::TheMembers);
}

#[test]
fn a_piece_from_the_server_takes_the_place_of_the_one_held_and_a_stranger_is_left_out() {
    // given: two pieces held
    let mut comments = vec![
        a_piece("first", Visibility::Members),
        a_piece("second", Visibility::Members),
    ];

    // when: the second comes back marked done, and one never held comes along
    listed::replaced_in(
        &mut comments,
        Comment {
            done: true,
            ..a_piece("second", Visibility::Members)
        },
    );
    listed::replaced_in(&mut comments, a_piece("stranger", Visibility::Members));

    // then: the second is replaced where it stood, and nothing else changed
    assert_eq!(named(&comments), ["first", "second"]);
    assert!(comments[1].done);
}

#[test]
fn readers_are_told_each_once_in_the_order_they_first_gave_any() {
    // given: pieces by two readers, mixed
    let pieces = [
        a_piece("ada-1", Visibility::Members),
        a_piece("bo-1", Visibility::Members),
        a_piece("ada-2", Visibility::Members),
    ];
    let writer = |piece: &Comment| piece.id.to_string()[..2].to_owned();

    // when: the readers are told, and what one of them gave
    let readers = listed::in_order_of_first(&pieces, writer);
    let by_ada = listed::written_by(&pieces, "ad", writer);

    // then: each reader comes once, where they first gave
    assert_eq!(readers, ["ad", "bo"]);
    // and: a reader's own pieces are theirs alone, in their order
    assert_eq!(named(&by_ada), ["ada-1", "ada-2"]);
}
