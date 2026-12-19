use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::readings::left_off::{Place, Progress};
use crate::speech;

/// How long the text rests before how far it was read is measured again.
const RESTING: Duration = Duration::from_millis(300);

/// A copy's way back and forward through it: opened again, it goes back to where its reader left off, saying so once,
/// with a way to the beginning; as they read on, and once as it opens, how far they got is kept.
/// A copy opened at a piece of feedback asked for stays there.
#[derive(Clone, Copy)]
pub struct WayThrough {
    progress: Progress,
    /// Whether going back is told, and the section gone back into, if it has a name.
    told: RwSignal<Option<Option<String>>>,
    /// Where the window was scrolled to on going back, so the note goes once the reader moved far from it.
    went_back_to: StoredValue<Option<f64>>,
    /// Whether the text is let rest before it is measured again.
    resting: StoredValue<bool>,
}

impl WayThrough {
    pub fn of(progress: Progress) -> Self {
        let way_through = Self {
            progress,
            told: RwSignal::new(None),
            went_back_to: StoredValue::new(None),
            resting: StoredValue::new(false),
        };
        way_through.go_back_once_drawn();
        way_through.measure_as_it_is_read();

        way_through
    }

    /// Once the text is drawn, goes back to where the reader left off, unless a piece of feedback was asked for,
    /// and keeps how far the text is read as it opens.
    fn go_back_once_drawn(self) {
        let pointed_at = window()
            .location()
            .search()
            .unwrap_or_default()
            .contains("feedback=");
        let place = self
            .progress
            .left_off
            .with_untracked(|held| held.as_ref().and_then(|held| held.place.clone()));
        _ = request_animation_frame(move || {
            if let Some(place) = place.filter(|_| !pointed_at)
                && let Some(block) = crate::readings::way_through::block_at(&place)
            {
                let at_the_top = ScrollIntoViewOptions::new();
                at_the_top.set_block(ScrollLogicalPosition::Start);
                block.scroll_into_view_with_scroll_into_view_options(&at_the_top);
                self.went_back_to.set_value(window().scroll_y().ok());
                self.told.set(Some(place.section.clone()));
            }
            self.measure();
        });
    }

    fn measure(self) {
        if let Some((furthest, place)) = crate::readings::way_through::measured() {
            self.progress.read_on(furthest, place);
        }
    }

    /// Measures how far the text is read each time it rests after scrolling,
    /// and stops telling of going back once the reader moved more than a window away from it.
    fn measure_as_it_is_read(self) {
        let measuring = window_event_listener(ev::scroll, move |_| {
            if self.resting.get_value() {
                return;
            }
            self.resting.set_value(true);
            _ = set_timeout(move || self.rested(), RESTING);
        });
        on_cleanup(move || measuring.remove());
    }

    fn rested(self) {
        _ = self.resting.try_set_value(false);
        self.measure();
        let scrolled = window().scroll_y().unwrap_or_default();
        let seen = crate::readings::way_through::window_height();
        if self
            .went_back_to
            .try_get_value()
            .flatten()
            .is_some_and(|back| (scrolled - back).abs() > seen)
        {
            _ = self.told.try_set(None);
        }
    }

    /// Goes to the beginning of the text, and stops telling of going back.
    fn start_again(self) {
        self.told.set(None);
        self.went_back_to.set_value(None);
        window().scroll_to_with_x_and_y(0.0, 0.0);
    }

    pub fn view(self) -> impl IntoView {
        move || {
            self.told.get().map(|section| {
                let back = match section {
                    Some(section) => {
                        let mut named = FluentArgs::new();
                        named.set("section", section);
                        speech::say_with_args("reading-back-in", &named)
                    }
                    None => speech::say("reading-back"),
                };

                html::div().class("left-off").role("status").child((
                    html::span().child(back),
                    html::button()
                        .r#type("button")
                        .class("turning")
                        .on(ev::click, move |_| self.start_again())
                        .child(speech::said("reading-from-the-beginning")),
                ))
            })
        }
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
    let spans = book.get_bounding_client_rect();
    let furthest = crate::readings::way_through::furthest_at(
        crate::readings::way_through::window_height(),
        spans.top(),
        spans.bottom(),
    );

    Some((furthest, crate::readings::way_through::place_in(&book)))
}

/// How far a text is read, in percent, from the height of the window and where the text's top and bottom lie in it.
/// The text ends half a window above its foot, and counts as read to the end from 99 percent on.
fn furthest_at(seen: f64, top: f64, bottom: f64) -> u8 {
    let length = bottom - seen / 2.0 - top;
    let share = if length <= 0.0 {
        1.0
    } else {
        ((seen - top) / length).clamp(0.0, 1.0)
    };
    if share >= 0.99 {
        100
    } else {
        (share * 100.0).floor() as u8
    }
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

    #[test]
    fn how_far_a_text_is_read_counts_from_its_top_to_half_a_window_above_its_foot() {
        // given: a window 800 high, over a text from 0 to 2400, so 2000 of it are counted
        let (seen, top, bottom) = (800.0, 0.0, 2400.0);

        // when: the text is measured at its top, half way, just short of 99 percent, at 99 percent, and past its end
        let at_the_top = furthest_at(seen, top, bottom);
        let half_way = furthest_at(seen, -200.0, 2200.0);
        let short_of_the_end = furthest_at(seen, -1170.0, 1230.0);
        let at_the_end = furthest_at(seen, -1185.0, 1215.0);
        let past = furthest_at(seen, -2000.0, 400.0);

        // then: the window's foot tells the share, read to the end from 99 percent on
        assert_eq!(at_the_top, 40);
        assert_eq!(half_way, 50);
        assert_eq!(short_of_the_end, 98);
        assert_eq!(at_the_end, 100);
        assert_eq!(past, 100);
    }

    #[test]
    fn a_text_shorter_than_half_a_window_is_read_at_once() {
        // given: a window 800 high, over a text 300 high
        let (seen, top, bottom) = (800.0, 0.0, 300.0);

        // when: it is measured
        let furthest = furthest_at(seen, top, bottom);

        // then: it is read to the end
        assert_eq!(furthest, 100);
    }
}
