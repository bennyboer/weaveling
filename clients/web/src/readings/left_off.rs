use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::kept;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

const KEPT: &str = "weaveling.read";

/// Where a reader was in a reading copy, and the furthest they got, as a share of it in percent, kept per device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOff {
    pub furthest: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// A block of a scene the reader had at the top of the window, and the section it lies in, to tell where that is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub scene: String,
    pub block: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

impl LeftOff {
    pub fn read_to_the_end(&self) -> bool {
        self.furthest >= 100
    }

    /// Reading on: the furthest point stays where it was unless this one lies beyond it, and the place moves.
    fn read_on(&self, furthest: u8, place: Option<Place>) -> Self {
        Self {
            furthest: self.furthest.max(furthest),
            place: place.or_else(|| self.place.clone()),
        }
    }
}

fn kept_as(copy: &ReadingCopyId) -> String {
    format!("{KEPT}.{copy}")
}

/// How far a reading copy was read on this device, if it was opened here at all.
pub fn recalled(copy: &ReadingCopyId) -> Option<LeftOff> {
    kept::recall(&crate::readings::left_off::kept_as(copy))
        .and_then(|kept| serde_json::from_str(&kept).ok())
}

/// How far one reading copy is read, as it changes while it is read, marked read or marked not read.
#[derive(Clone, Copy)]
pub struct Progress {
    copy: StoredValue<ReadingCopyId>,
    pub(crate) left_off: RwSignal<Option<LeftOff>>,
}

impl Progress {
    pub fn of(copy: ReadingCopyId) -> Self {
        let left_off = crate::readings::left_off::recalled(&copy);

        Self {
            copy: StoredValue::new(copy),
            left_off: RwSignal::new(left_off),
        }
    }

    pub fn left_off(self) -> Option<LeftOff> {
        self.left_off.get()
    }

    pub fn read_to_the_end(self) -> bool {
        self.left_off
            .with(|held| held.as_ref().is_some_and(LeftOff::read_to_the_end))
    }

    /// Counts the copy as read to the end, keeping the place.
    pub fn mark_read(self) {
        let place = self
            .left_off
            .with_untracked(|held| held.as_ref().and_then(|held| held.place.clone()));
        self.keep(LeftOff {
            furthest: 100,
            place,
        });
    }

    /// Forgets how far the copy was read, and where.
    pub fn mark_not_read(self) {
        self.left_off.set(None);
        self.copy
            .with_value(|copy| kept::forget(&crate::readings::left_off::kept_as(copy)));
    }

    /// Marks the copy read, or not read again where it was read to the end.
    pub fn turn_read(self) {
        if self.read_to_the_end() {
            self.mark_not_read();
        } else {
            self.mark_read();
        }
    }

    pub(crate) fn read_on(self, furthest: u8, place: Option<Place>) {
        let now = self
            .left_off
            .with_untracked(|held| held.clone().unwrap_or_default().read_on(furthest, place));
        if self
            .left_off
            .with_untracked(|held| held.as_ref() != Some(&now))
        {
            self.keep(now);
        }
    }

    fn keep(self, left_off: LeftOff) {
        if let Ok(written) = serde_json::to_string(&left_off) {
            self.copy
                .with_value(|copy| kept::keep(&crate::readings::left_off::kept_as(copy), &written));
        }
        self.left_off.set(Some(left_off));
    }
}

/// What a copy says of how far it was read: to the end, or a share of it; nothing where it was never opened here.
pub fn how_far(left_off: Option<&LeftOff>) -> Option<String> {
    let left_off = left_off?;
    if left_off.read_to_the_end() {
        return Some(speech::say("copy-read-to-the-end"));
    }
    let mut told = FluentArgs::new();
    told.set("percent", left_off.furthest);

    Some(speech::say_with_args("copy-read-percent", &told))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_place(block: &str) -> Place {
        Place {
            scene: "scene_1".to_owned(),
            block: block.to_owned(),
            section: Some("Morning".to_owned()),
        }
    }

    #[test]
    fn reading_back_keeps_the_furthest_point_but_moves_the_place() {
        // given: a copy read to 60 percent, last at the fourth block
        let left_off = LeftOff {
            furthest: 60,
            place: Some(a_place("3")),
        };

        // when: the reader goes back to the first block, at 20 percent
        let now = left_off.read_on(20, Some(a_place("0")));

        // then: the furthest point stays, and the place is the first block
        assert_eq!(now.furthest, 60);
        assert_eq!(now.place, Some(a_place("0")));
    }

    #[test]
    fn reading_on_beyond_the_furthest_point_moves_it() {
        // given: a copy read to 60 percent
        let left_off = LeftOff {
            furthest: 60,
            place: None,
        };

        // when: the reader reads on to 80 percent, at no block
        let now = left_off.read_on(80, None);

        // then: the furthest point is 80 percent, and no place is made up
        assert_eq!(now.furthest, 80);
        assert_eq!(now.place, None);
    }

    #[test]
    fn a_copy_counts_as_read_once_it_is_read_to_the_end() {
        // expect: read to the end at the whole of it, and not before
        assert!(
            LeftOff {
                furthest: 100,
                place: None
            }
            .read_to_the_end()
        );
        assert!(
            !LeftOff {
                furthest: 99,
                place: None
            }
            .read_to_the_end()
        );
    }

    #[test]
    fn how_far_a_copy_was_read_is_kept_as_written_and_read_back() {
        // given: a copy read to 40 percent, in the morning
        let left_off = LeftOff {
            furthest: 40,
            place: Some(a_place("2")),
        };

        // when: it is written as kept, and read back
        let written = serde_json::to_string(&left_off).expect("it is written");
        let read: LeftOff = serde_json::from_str(&written).expect("it is read back");

        // then: it is as it was
        assert_eq!(read, left_off);
    }
}
