use std::time::Duration;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, Range};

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
    let Marks {
        text,
        marked,
        resting,
        actions,
        tapped,
    } = marks;
    let shown = RwSignal::new(None::<Shown>);
    let card: NodeRef<html::Div> = NodeRef::new();
    let waiting = StoredValue::new_local(None::<TimeoutHandle>);
    let wait = move |then: Box<dyn FnOnce()>, after: Duration| {
        if let Some(waited) = waiting.try_update_value(Option::take).flatten() {
            waited.clear();
        }
        waiting.set_value(set_timeout(then, after).ok());
    };
    let on_the_card = move |target: Option<Element>| {
        card.get_untracked()
            .zip(target)
            .is_some_and(|(card, target)| card.contains(Some(&target)))
    };

    let moving = window_event_listener(ev::pointermove, move |event| {
        if event.pointer_type() == "touch" {
            return;
        }
        let target = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok());
        if on_the_card(target.clone()) {
            if let Some(waited) = waiting.try_update_value(Option::take).flatten() {
                waited.clear();
            }
            return;
        }
        let in_the_text = target
            .and_then(|target| target.closest(text).ok().flatten())
            .is_some();
        if !in_the_text {
            if shown.with_untracked(Option::is_some) {
                wait(Box::new(move || _ = shown.try_set(None)), STRAYING);
            }
            return;
        }
        let at = (f64::from(event.client_x()), f64::from(event.client_y()));
        wait(
            Box::new(move || {
                let found = crate::feedback::under_the_mark::shown_at(at, marked());
                if shown.try_with_untracked(|held| held != &found) == Some(true) {
                    _ = shown.try_set(found);
                }
            }),
            resting,
        );
    });
    let tapping = window_event_listener(ev::pointerup, move |event| {
        if event.pointer_type() != "touch" {
            return;
        }
        let selecting = window()
            .get_selection()
            .ok()
            .flatten()
            .is_some_and(|selected| !selected.is_collapsed());
        let in_the_text = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .and_then(|target| target.closest(text).ok().flatten())
            .is_some();
        if selecting || !in_the_text {
            return;
        }
        let at = (f64::from(event.client_x()), f64::from(event.client_y()));
        if let Some(found) = crate::feedback::under_the_mark::shown_at(at, marked())
            && let Some(first) = found.pieces.into_iter().next()
        {
            tapped(first);
        }
    });
    let scrolling = window_event_listener(ev::scroll, move |_| _ = shown.try_set(None));
    let escaping = window_event_listener(ev::keydown, move |pressed| {
        if pressed.key() == "Escape" {
            _ = shown.try_set(None);
        }
    });
    on_cleanup(move || {
        moving.remove();
        tapping.remove();
        scrolling.remove();
        escaping.remove();
        if let Some(waited) = waiting.try_update_value(Option::take).flatten() {
            waited.clear();
        }
    });

    move || {
        shown.get().map(|held| {
            let more = held.pieces.len().saturating_sub(SHOWN_AT_MOST);
            let wide = window()
                .inner_width()
                .ok()
                .and_then(|width| width.as_f64())
                .unwrap_or_default();
            let left = held.left.min(wide - 392.0).max(8.0);

            html::div()
                .node_ref(card)
                .class("mark-card")
                .role("dialog")
                .attr("aria-label", speech::said("mark-card"))
                .style(("top", format!("{}px", held.below + 6.0)))
                .style(("left", format!("{left}px")))
                .child((
                    held.pieces
                        .into_iter()
                        .take(SHOWN_AT_MOST)
                        .map(|piece| {
                            crate::feedback::under_the_mark::piece_shown(piece, actions, shown)
                        })
                        .collect::<Vec<_>>(),
                    (more > 0).then(|| {
                        let mut told = FluentArgs::new();
                        told.set("count", more);
                        html::p()
                            .class("more")
                            .child(speech::say_with("mark-card-more", &told))
                    }),
                ))
        })
    }
}

/// One piece in the card: who gave it, when and which kind, its words cut after a few lines,
/// its replies and whether it is done, and what may be done with it, which closes the card.
fn piece_shown<A>(piece: Feedback, actions: A, shown: RwSignal<Option<Shown>>) -> impl IntoView
where
    A: Fn(Feedback) -> AnyView + Copy + Send + Sync + 'static,
{
    let mut replies = FluentArgs::new();
    replies.set("count", piece.replies);
    let told = (
        (piece.replies > 0).then(|| speech::say_with("mark-card-replies", &replies)),
        piece.done.then(|| speech::say("mark-card-done")),
    );
    let told = [told.0, told.1].into_iter().flatten().collect::<Vec<_>>();

    html::article().class("mark-piece").child((
        crate::feedback::column::who(&piece),
        html::div()
            .class("said")
            .child(crate::feedback::column::said(&piece.comment, piece.erased)),
        html::div().class("foot").child((
            html::span().class("told").child(told.join(" · ")),
            html::div()
                .class("mark-actions")
                .on(ev::click, move |_| shown.set(None))
                .child(actions(piece)),
        )),
    ))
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
