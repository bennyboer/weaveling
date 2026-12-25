use serde_json::Value;

use crate::shared::networking::working_copy::ahead::Ahead;
use live_contract::FrameDTO;

fn a_frame(version: u64) -> FrameDTO {
    FrameDTO {
        of: None,
        version,
        at: None,
        event: Value::Null,
    }
}

fn kept(versions: &[u64]) -> Ahead {
    let mut ahead = Ahead::default();
    for version in versions {
        ahead.keep(a_frame(*version));
    }
    ahead
}

#[test]
fn the_change_right_after_what_is_held_is_taken_out() {
    // given: changes kept ahead of version 3
    let mut ahead = kept(&[5, 4]);

    // when: the next after version 3 is asked for
    let next = ahead.next_after(3);

    // then: version 4 comes out
    assert_eq!(next.map(|told| told.version), Some(4));
    // and: version 5 is still kept
    assert!(!ahead.is_empty());
}

#[test]
fn nothing_comes_out_while_a_version_in_between_is_missing() {
    // given: a change kept two versions ahead
    let mut ahead = kept(&[5]);

    // when: the next after version 3 is asked for
    let next = ahead.next_after(3);

    // then: nothing comes out
    assert!(next.is_none());
    // and: version 5 is still kept
    assert!(!ahead.is_empty());
}

#[test]
fn changes_no_newer_than_what_is_held_are_let_go() {
    // given: changes kept, some of them overtaken by a reading
    let mut ahead = kept(&[4, 5, 6]);

    // when: the next after version 5 is asked for
    let next = ahead.next_after(5);

    // then: version 6 comes out
    assert_eq!(next.map(|told| told.version), Some(6));
    // and: the older ones are gone
    assert!(ahead.is_empty());
}

#[test]
fn a_change_told_twice_is_kept_once() {
    // given: the same version told twice
    let mut ahead = kept(&[4, 4]);

    // when: the next after version 3 is taken out
    let first = ahead.next_after(3);

    // then: it comes out once, and nothing is left
    assert!(first.is_some());
    assert!(ahead.is_empty());
}

#[test]
fn letting_go_leaves_nothing_kept() {
    // given: changes kept
    let mut ahead = kept(&[4, 6]);

    // when: they are let go
    ahead.let_go();

    // then: nothing is kept
    assert!(ahead.is_empty());
}
