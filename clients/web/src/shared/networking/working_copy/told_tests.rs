use serde_json::{Value, json};

use crate::shared::networking::working_copy::{Heard, Told, Versioned};
use live_contract::FrameDTO;

#[derive(Debug, Clone, PartialEq)]
struct Count {
    version: u64,
    counted: u64,
}

impl Versioned for Count {
    fn version(&self) -> u64 {
        self.version
    }
}

fn a_count_at(version: u64) -> Count {
    Count {
        version,
        counted: 10,
    }
}

fn a_frame(version: u64, event: Value) -> FrameDTO {
    FrameDTO {
        of: None,
        version,
        at: None,
        event,
    }
}

fn added(held: Count, by: u64) -> Option<Count> {
    Some(Count {
        version: held.version + 1,
        counted: held.counted + by,
    })
}

#[test]
fn the_next_version_told_is_taken_in_on_what_is_held() {
    // when: the version after the one held is told
    let next = crate::shared::networking::working_copy::told::told_next(
        a_count_at(3),
        a_frame(4, json!(5)),
        added,
    );

    // then: it is what the change makes of what is held
    assert_eq!(
        next,
        Some(Count {
            version: 4,
            counted: 15
        })
    );
}

#[test]
fn a_version_skipped_or_a_change_not_understood_is_not_taken_in() {
    // expect: a change two versions on is not taken in
    assert_eq!(
        crate::shared::networking::working_copy::told::told_next(
            a_count_at(3),
            a_frame(5, json!(5)),
            added
        ),
        None
    );
    // and: nor is one that does not read as a change
    assert_eq!(
        crate::shared::networking::working_copy::told::told_next(
            a_count_at(3),
            a_frame(4, json!("five")),
            added
        ),
        None
    );
}

fn a_frame_of(of: Option<&str>, version: u64, event: Value) -> FrameDTO {
    FrameDTO {
        of: of.map(str::to_owned),
        ..a_frame(version, event)
    }
}

fn counted_by(held: Option<&Count>, heard: Heard<String, u64>) -> Option<Told<Count>> {
    Some(Told::Changed(Count {
        version: heard.version,
        counted: held.map_or(0, |held| held.counted) + heard.event,
    }))
}

#[test]
fn a_change_to_the_next_version_is_what_the_feature_says_it_does() {
    // when: the version after the one held is told, and a change to an item not held
    let next = crate::shared::networking::working_copy::told::told_about(
        Some(&a_count_at(3)),
        a_frame_of(Some("count_1"), 4, json!(5)),
        counted_by,
    );
    let begun = crate::shared::networking::working_copy::told::told_about(
        None,
        a_frame_of(Some("count_2"), 7, json!(5)),
        counted_by,
    );

    // then: each is what the change does to the item held, or to none
    assert_eq!(
        next,
        Some(Told::Changed(Count {
            version: 4,
            counted: 15
        }))
    );
    assert_eq!(
        begun,
        Some(Told::Changed(Count {
            version: 7,
            counted: 5
        }))
    );
}

#[test]
fn a_change_already_held_leaves_the_item_unchanged() {
    // expect: a change at the version held, or an older one, changes nothing
    for version in [2, 3] {
        assert_eq!(
            crate::shared::networking::working_copy::told::told_about(
                Some(&a_count_at(3)),
                a_frame_of(Some("count_1"), version, json!(5)),
                counted_by,
            ),
            Some(Told::Unchanged)
        );
    }
}

#[test]
fn what_cannot_be_told_about_asks_for_the_list_again() {
    // given: a version skipped, an event not understood, and a change about no item
    let cases = [
        (
            "a version skipped",
            a_frame_of(Some("count_1"), 5, json!(5)),
        ),
        (
            "an event not understood",
            a_frame_of(Some("count_1"), 4, json!("five")),
        ),
        ("a change about no item", a_frame_of(None, 4, json!(5))),
    ];

    // then: none of them can be told about
    for (case, told) in cases {
        assert_eq!(
            crate::shared::networking::working_copy::told::told_about(
                Some(&a_count_at(3)),
                told,
                counted_by
            ),
            None,
            "{case}"
        );
    }
}
