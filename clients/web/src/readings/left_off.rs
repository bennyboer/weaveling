use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use web_sys::{Element, ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::kept;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

const KEPT: &str = "weaveling.read";

/// How long the text rests before how far it was read is measured again.
const RESTING: Duration = Duration::from_millis(300);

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
    left_off: RwSignal<Option<LeftOff>>,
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

    fn read_on(self, furthest: u8, place: Option<Place>) {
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

    Some(speech::say_with("copy-read-percent", &told))
}

/// A copy's way back and forward through it: opened again, it goes back to where its reader left off, saying so once,
/// with a way to the beginning; as they read on, and once as it opens, how far they got is kept.
/// A copy opened at a piece of feedback asked for stays there.
pub fn followed(progress: Progress) -> impl IntoView {
    let told = RwSignal::new(None::<Option<String>>);
    let went_back_to = StoredValue::new(None::<f64>);
    let resting = StoredValue::new(false);

    let pointed_at = window()
        .location()
        .search()
        .unwrap_or_default()
        .contains("feedback=");
    let place = progress
        .left_off
        .with_untracked(|held| held.as_ref().and_then(|held| held.place.clone()));
    _ = request_animation_frame(move || {
        if let Some(place) = place.filter(|_| !pointed_at)
            && let Some(block) = crate::readings::left_off::block_at(&place)
        {
            let at_the_top = ScrollIntoViewOptions::new();
            at_the_top.set_block(ScrollLogicalPosition::Start);
            block.scroll_into_view_with_scroll_into_view_options(&at_the_top);
            went_back_to.set_value(window().scroll_y().ok());
            told.set(Some(place.section.clone()));
        }
        if let Some((furthest, place)) = crate::readings::left_off::measured() {
            progress.read_on(furthest, place);
        }
    });

    let measuring = window_event_listener(ev::scroll, move |_| {
        if resting.get_value() {
            return;
        }
        resting.set_value(true);
        _ = set_timeout(
            move || {
                _ = resting.try_set_value(false);
                if let Some((furthest, place)) = crate::readings::left_off::measured() {
                    progress.read_on(furthest, place);
                }
                let scrolled = window().scroll_y().unwrap_or_default();
                let seen = crate::readings::left_off::window_height();
                if went_back_to
                    .try_get_value()
                    .flatten()
                    .is_some_and(|back| (scrolled - back).abs() > seen)
                {
                    _ = told.try_set(None);
                }
            },
            RESTING,
        );
    });
    on_cleanup(move || measuring.remove());

    move || {
        told.get().map(|section| {
            let back = match section {
                Some(section) => {
                    let mut named = FluentArgs::new();
                    named.set("section", section);
                    speech::say_with("reading-back-in", &named)
                }
                None => speech::say("reading-back"),
            };

            html::div().class("left-off").role("status").child((
                html::span().child(back),
                html::button()
                    .r#type("button")
                    .class("turning")
                    .on(ev::click, move |_| {
                        told.set(None);
                        went_back_to.set_value(None);
                        window().scroll_to_with_x_and_y(0.0, 0.0);
                    })
                    .child(speech::said("reading-from-the-beginning")),
            ))
        })
    }
}

fn window_height() -> f64 {
    window()
        .inner_height()
        .ok()
        .and_then(|height| height.as_f64())
        .unwrap_or_default()
}

fn block_at(place: &Place) -> Option<Element> {
    document()
        .query_selector(&format!(
            ".reading-view .book [data-scene=\"{}\"] [data-block=\"{}\"]",
            place.scene, place.block
        ))
        .ok()
        .flatten()
}

/// How far the text is read, from where the window's foot lies in it, and the block at the window's top with its section.
/// The text ends half a window above its foot, as half a window is left free below it.
fn measured() -> Option<(u8, Option<Place>)> {
    let book = document()
        .query_selector(".reading-view .book")
        .ok()
        .flatten()?;
    let seen = crate::readings::left_off::window_height();
    let spans = book.get_bounding_client_rect();
    let length = spans.bottom() - seen / 2.0 - spans.top();
    let share = if length <= 0.0 {
        1.0
    } else {
        ((seen - spans.top()) / length).clamp(0.0, 1.0)
    };
    let furthest = if share >= 0.99 {
        100
    } else {
        (share * 100.0).floor() as u8
    };

    Some((furthest, crate::readings::left_off::place_in(&book)))
}

fn place_in(book: &Element) -> Option<Place> {
    let blocks = book.query_selector_all("[data-scene] [data-block]").ok()?;
    let block = (0..blocks.length())
        .filter_map(|nth| blocks.item(nth))
        .filter_map(|node| node.dyn_into::<Element>().ok())
        .find(|block| block.get_bounding_client_rect().bottom() > 0.0)?;
    let scene = block.closest("[data-scene]").ok().flatten()?;
    let headings = book.query_selector_all("[id^=\"section-\"]").ok()?;
    let section = (0..headings.length())
        .filter_map(|nth| headings.item(nth))
        .filter_map(|node| node.dyn_into::<Element>().ok())
        .take_while(|heading| {
            heading.get_bounding_client_rect().top() <= block.get_bounding_client_rect().top()
        })
        .last()
        .and_then(|heading| heading.text_content());

    Some(Place {
        scene: scene.get_attribute("data-scene")?,
        block: block.get_attribute("data-block")?,
        section,
    })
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
