use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, PointerEvent, Range};

use crate::feedback::model::Feedback;
use crate::speech;

/// How many pieces a card shows at most; the rest are counted below them.
const SHOWN_AT_MOST: usize = 3;

/// How far from the words under the pointer, in pixels, still counts as on them.
const SLACK: f64 = 2.0;

/// How long the pointer may stray from a mark and its card before the card goes.
const STRAYING: Duration = Duration::from_millis(300);

/// Where a card stands, below the line of the words under the pointer, and the pieces on those words, oldest first.
#[derive(Clone, PartialEq)]
struct Shown {
    pieces: Vec<Feedback>,
    below: f64,
    left: f64,
}

/// A piece of feedback with the stretch of words it is about, found in the text as it is drawn now.
pub(crate) struct MarkedPiece {
    pub piece: Feedback,
    pub words: Range,
}

/// Where the marks lie, what is under them, and what may be done with each piece there.
pub(crate) struct Marks<M, A, T> {
    /// Where the text the marks lie in is, as a selector.
    pub text: &'static str,
    /// The pieces marked in the text, each with its words as they are drawn now.
    pub marked: M,
    /// How long the pointer rests on a mark before its card shows.
    pub resting: Duration,
    /// What may be done with a piece, below its words in the card.
    pub actions: A,
    /// What a tap on a mark does, as on touch there is no pointer to rest.
    pub tapped: T,
}

/// A card that shows the pieces under the pointer once it rests on a mark, below the mark's line:
/// who gave each, which kind, when, its words, its replies and whether it is done, and what may be done with it.
/// The card stays while the pointer moves into it, and goes as it strays, as the page scrolls, or on Escape.
/// A tap on a mark, as on touch, does what the marks ask at once, with no card.
pub(crate) fn card_on_the_marks<M, A, T>(marks: Marks<M, A, T>) -> impl IntoView
where
    M: Fn() -> Vec<MarkedPiece> + Copy + Send + Sync + 'static,
    A: Fn(Feedback) -> AnyView + Copy + Send + Sync + 'static,
    T: Fn(Feedback) + Copy + 'static,
{
    MarkCard::on(marks).view()
}

/// The card on the marks in a text, as it follows the pointer: what it shows, if anything, where it is drawn,
/// and what it waits to do once the pointer rests or strays.
/// Built once, it listens to the pointer, taps, scrolling and Escape for as long as the text is shown.
#[derive(Clone, Copy)]
struct MarkCard<M, A, T: 'static> {
    text: &'static str,
    marked: M,
    resting: Duration,
    actions: A,
    /// What a tap on a mark does, held apart as it need not be sent between threads.
    tapped: StoredValue<T, LocalStorage>,
    shown: RwSignal<Option<Shown>>,
    card: NodeRef<html::Div>,
    waiting: StoredValue<Option<TimeoutHandle>, LocalStorage>,
}

impl<M, A, T> MarkCard<M, A, T>
where
    M: Fn() -> Vec<MarkedPiece> + Copy + Send + Sync + 'static,
    A: Fn(Feedback) -> AnyView + Copy + Send + Sync + 'static,
    T: Fn(Feedback) + Copy + 'static,
{
    fn on(marks: Marks<M, A, T>) -> Self {
        let card = Self {
            text: marks.text,
            marked: marks.marked,
            resting: marks.resting,
            actions: marks.actions,
            tapped: StoredValue::new_local(marks.tapped),
            shown: RwSignal::new(None),
            card: NodeRef::new(),
            waiting: StoredValue::new_local(None),
        };
        let moving = window_event_listener(ev::pointermove, move |event| card.pointed(&event));
        let tapping = window_event_listener(ev::pointerup, move |event| card.tapped(&event));
        let scrolling = window_event_listener(ev::scroll, move |_| card.put_away());
        let escaping = window_event_listener(ev::keydown, move |pressed| {
            if pressed.key() == "Escape" {
                card.put_away();
            }
        });
        on_cleanup(move || {
            moving.remove();
            tapping.remove();
            scrolling.remove();
            escaping.remove();
            card.stop_waiting();
        });

        card
    }

    fn put_away(self) {
        _ = self.shown.try_set(None);
    }

    /// Does something after a while, in place of whatever was waiting.
    fn wait(self, then: Box<dyn FnOnce()>, after: Duration) {
        self.stop_waiting();
        self.waiting.set_value(set_timeout(then, after).ok());
    }

    fn stop_waiting(self) {
        if let Some(waited) = self.waiting.try_update_value(Option::take).flatten() {
            waited.clear();
        }
    }

    fn on_the_card(self, target: Option<&Element>) -> bool {
        self.card
            .get_untracked()
            .zip(target)
            .is_some_and(|(card, target)| card.contains(Some(target)))
    }

    fn in_the_text(self, target: Option<&Element>) -> bool {
        target
            .and_then(|target| target.closest(self.text).ok().flatten())
            .is_some()
    }

    /// The pointer moved: on the card, it stays; off the text, it goes after a while;
    /// on the text, once the pointer rests, it shows what lies under it.
    fn pointed(self, event: &PointerEvent) {
        if event.pointer_type() == "touch" {
            return;
        }
        let target = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok());
        if self.on_the_card(target.as_ref()) {
            self.stop_waiting();
            return;
        }
        if !self.in_the_text(target.as_ref()) {
            if self.shown.with_untracked(Option::is_some) {
                self.wait(Box::new(move || self.put_away()), STRAYING);
            }
            return;
        }
        let at = (f64::from(event.client_x()), f64::from(event.client_y()));
        self.wait(
            Box::new(move || {
                let found = crate::feedback::under_the_mark::shown_at(at, (self.marked)());
                if self.shown.try_with_untracked(|held| held != &found) == Some(true) {
                    _ = self.shown.try_set(found);
                }
            }),
            self.resting,
        );
    }

    /// A tap on a mark, as on touch, does what the marks ask with the oldest piece there; a selection is left alone.
    fn tapped(self, event: &PointerEvent) {
        if event.pointer_type() != "touch" {
            return;
        }
        let selecting = window()
            .get_selection()
            .ok()
            .flatten()
            .is_some_and(|selected| !selected.is_collapsed());
        let target = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok());
        if selecting || !self.in_the_text(target.as_ref()) {
            return;
        }
        let at = (f64::from(event.client_x()), f64::from(event.client_y()));
        if let Some(found) = crate::feedback::under_the_mark::shown_at(at, (self.marked)())
            && let Some(first) = found.pieces.into_iter().next()
        {
            self.tapped.with_value(|tapped| tapped(first));
        }
    }

    fn view(self) -> impl IntoView {
        move || self.shown.get().map(|held| self.card(held))
    }

    /// The card with the first few pieces under the mark, and how many more there are, kept inside the window.
    fn card(self, held: Shown) -> impl IntoView {
        let more = held.pieces.len().saturating_sub(SHOWN_AT_MOST);
        let wide = window()
            .inner_width()
            .ok()
            .and_then(|width| width.as_f64())
            .unwrap_or_default();
        let left = crate::feedback::under_the_mark::card_left(held.left, wide);

        html::div()
            .node_ref(self.card)
            .class("mark-card")
            .role("dialog")
            .attr("aria-label", speech::said("mark-card"))
            .style(("top", format!("{}px", held.below + 6.0)))
            .style(("left", format!("{left}px")))
            .child((
                held.pieces
                    .into_iter()
                    .take(SHOWN_AT_MOST)
                    .map(|piece| self.piece_shown(piece))
                    .collect::<Vec<_>>(),
                (more > 0).then(|| {
                    let mut told = FluentArgs::new();
                    told.set("count", more);
                    html::p()
                        .class("more")
                        .child(speech::say_with_args("mark-card-more", &told))
                }),
            ))
    }

    /// One piece in the card: who gave it, when and which kind, its words cut after a few lines,
    /// its replies and whether it is done, and what may be done with it, which closes the card.
    fn piece_shown(self, piece: Feedback) -> impl IntoView {
        let mut replies = FluentArgs::new();
        replies.set("count", piece.replies);
        let told = [
            (piece.replies > 0).then(|| speech::say_with_args("mark-card-replies", &replies)),
            piece.done.then(|| speech::say("mark-card-done")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        let shown = self.shown;

        html::article().class("mark-piece").child((
            crate::feedback::piece_shown::who(&piece),
            html::div()
                .class("said")
                .child(crate::feedback::comment_shown::said(
                    &piece.comment,
                    piece.erased,
                )),
            html::div().class("foot").child((
                html::span().class("told").child(told.join(" · ")),
                html::div()
                    .class("mark-actions")
                    .on(ev::click, move |_| shown.set(None))
                    .child((self.actions)(piece)),
            )),
        ))
    }
}

/// How wide a card is, with its margin to the window's right edge.
const CARD_WIDE: f64 = 392.0;

/// How far a card keeps from the window's left edge.
const CARD_MARGIN: f64 = 8.0;

/// Where a card's left edge stands: below the mark, but kept inside the window.
fn card_left(left: f64, wide: f64) -> f64 {
    left.min(wide - CARD_WIDE).max(CARD_MARGIN)
}

/// The pieces whose words lie under a point, oldest first, and where their card stands: below the line under the point.
fn shown_at(at: (f64, f64), marked: Vec<MarkedPiece>) -> Option<Shown> {
    let (x, y) = at;
    let mut line = None;
    let mut pieces = Vec::new();
    for MarkedPiece { piece, words } in marked {
        let Some(lines) = words.get_client_rects() else {
            continue;
        };
        let under = (0..lines.length())
            .filter_map(|nth| lines.item(nth))
            .find(|box_of| {
                x >= box_of.left() - SLACK
                    && x <= box_of.right() + SLACK
                    && y >= box_of.top() - SLACK
                    && y <= box_of.bottom() + SLACK
            });
        if let Some(under) = under {
            line.get_or_insert((under.bottom(), under.left()));
            pieces.push(piece);
        }
    }
    let (below, left) = line?;
    pieces.sort_by_key(|piece| piece.submitted_at.unwrap_or(piece.written_at));

    Some(Shown {
        pieces,
        below,
        left,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_stands_below_its_mark_where_the_window_has_room() {
        // expect: its left edge is the mark's
        assert_eq!(card_left(100.0, 1200.0), 100.0);
    }

    #[test]
    fn a_card_is_kept_inside_the_window() {
        // expect: near the right edge it moves left, so it fits
        assert_eq!(card_left(1000.0, 1200.0), 1200.0 - CARD_WIDE);
        // and: in a narrow window it keeps its margin on the left
        assert_eq!(card_left(100.0, 300.0), CARD_MARGIN);
    }
}
