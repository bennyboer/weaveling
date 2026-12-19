use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, Node, Range};

use crate::feedback::column::Commenting;
use crate::feedback::model::{FeedbackKind, ReadingCopyPlace};
use crate::scenes::model::SceneId;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// A passage selected in the text, offered to be commented on, and where the offer stands below it in the text.
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    place: ReadingCopyPlace,
    top: f64,
    left: f64,
}

/// How long a selection must rest before it is offered to be commented on, when no release of a button or a key ends it,
/// as when a selection is made and drawn out by touch.
const SETTLED_AFTER: Duration = Duration::from_millis(250);

/// The offer to comment on what is selected in a copy's text: a button by the selection,
/// and beside it one to leave a remark for whoever may, shown once a selection is made and gone once it is.
/// A selection made with the mouse or the keys is offered as the button or key is let go;
/// one made by touch, which lets go of nothing the page hears, once it has rested a moment.
#[derive(Clone, Copy)]
pub struct PassageOffer {
    offer: RwSignal<Option<Offer>>,
    commenting: Commenting,
    /// Whether a mouse button is held down, so the selection is offered only once it is let go.
    pressing: StoredValue<bool>,
    /// The wait for a selection made by touch to rest, until it is offered.
    resting: StoredValue<Option<TimeoutHandle>, LocalStorage>,
}

impl PassageOffer {
    pub fn in_the_text(commenting: Commenting) -> Self {
        let passage_offer = Self {
            offer: RwSignal::new(None),
            commenting,
            pressing: StoredValue::new(false),
            resting: StoredValue::new_local(None),
        };
        passage_offer.follow_the_selection();

        passage_offer
    }

    /// Offers what is selected now, or nothing where nothing is.
    fn look(self) {
        _ = self.offer.try_set(crate::readings::passage::selected());
    }

    fn stop_resting(self) {
        if let Some(waiting) = self.resting.try_update_value(Option::take).flatten() {
            waiting.clear();
        }
    }

    /// A selection changed: gone, the offer goes with it; made by touch, it is offered once it rests.
    fn selection_changed(self) {
        self.stop_resting();
        let nothing_selected = window()
            .get_selection()
            .ok()
            .flatten()
            .is_none_or(|selection| selection.is_collapsed());
        if nothing_selected {
            _ = self.offer.try_set(None);
        } else if !self.pressing.get_value() {
            self.resting
                .set_value(set_timeout(move || self.look(), SETTLED_AFTER).ok());
        }
    }

    /// Begins feedback of a kind on the passage offered, and lets go of the selection.
    fn begin(self, place: ReadingCopyPlace, kind: FeedbackKind) {
        self.commenting.begin(place, kind);
        if let Ok(Some(selection)) = window().get_selection() {
            _ = selection.remove_all_ranges();
        }
        self.offer.set(None);
    }

    fn follow_the_selection(self) {
        let pressed = window_event_listener(ev::pointerdown, move |event| {
            if event.pointer_type() == "mouse" {
                self.pressing.set_value(true);
            }
        });
        let after_pointer = window_event_listener(ev::pointerup, move |_| {
            self.pressing.set_value(false);
            self.look();
        });
        let after_keys = window_event_listener(ev::keyup, move |_| self.look());
        let changed: Closure<dyn Fn()> = Closure::new(move || self.selection_changed());
        _ = document()
            .add_event_listener_with_callback("selectionchange", changed.as_ref().unchecked_ref());
        let changed = StoredValue::new_local(Some(changed));
        on_cleanup(move || {
            pressed.remove();
            after_pointer.remove();
            after_keys.remove();
            self.stop_resting();
            if let Some(changed) = changed.try_update_value(Option::take).flatten() {
                _ = document().remove_event_listener_with_callback(
                    "selectionchange",
                    changed.as_ref().unchecked_ref(),
                );
            }
        });
    }

    pub fn view(self) -> impl IntoView {
        move || {
            self.offer.get().map(|Offer { place, top, left }| {
                let place = StoredValue::new(place);

                html::div()
                    .class("passage-offer")
                    .style(("top", format!("{top}px")))
                    .style(("left", format!("{left}px")))
                    .child((
                        self.button(
                            place,
                            FeedbackKind::Comment,
                            Icon::Comment,
                            "feedback-comment-on-passage",
                        ),
                        self.commenting.may_remark().then(|| {
                            self.button(
                                place,
                                FeedbackKind::Remark,
                                Icon::Remark,
                                "feedback-remark-on-passage",
                            )
                        }),
                    ))
            })
        }
    }

    fn button(
        self,
        place: StoredValue<ReadingCopyPlace>,
        kind: FeedbackKind,
        icon: Icon,
        named: &'static str,
    ) -> impl IntoView {
        html::button()
            .r#type("button")
            .class("comment-passage")
            .class(("remark", kind == FeedbackKind::Remark))
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| self.begin(place.get_value(), kind))
            .child((icons::mark(icon), html::span().child(speech::said(named))))
    }
}

/// The passage selected in the text, if any, and where to offer commenting on it.
/// A passage lies within one block: a selection that runs on past its first block is cut at that block's end.
/// Its edges are trimmed of white space, and its stretch is counted in characters from the block's start.
fn selected() -> Option<Offer> {
    let selection = window().get_selection().ok()??;
    if selection.is_collapsed() || selection.range_count() == 0 {
        return None;
    }
    let range = selection.get_range_at(0).ok()?;
    let block = element_of(&range.start_container().ok()?)?
        .closest("[data-block]")
        .ok()??;
    let scene = block.closest("[data-scene]").ok()??;
    let book = block.closest(".book").ok()??;

    let cut = range.clone_range();
    let block_node: &Node = block.as_ref();
    if !block_node.contains(Some(&range.end_container().ok()?)) {
        cut.set_end(block_node, block_node.child_nodes().length())
            .ok()?;
    }
    let before = document().create_range().ok()?;
    before.set_start(block_node, 0).ok()?;
    before
        .set_end(&cut.start_container().ok()?, cut.start_offset().ok()?)
        .ok()?;

    let chosen = String::from(cut.to_string());
    let quote = chosen.trim();
    if quote.is_empty() {
        return None;
    }
    let leading = chosen.chars().count() - chosen.trim_start().chars().count();
    let from = String::from(before.to_string()).chars().count() + leading;
    let to = from + quote.chars().count();

    let shown = last_line_of(&cut)?;
    let within = book.get_bounding_client_rect();

    Some(Offer {
        place: ReadingCopyPlace::Passage {
            scene: SceneId::from(scene.get_attribute("data-scene")?),
            block_path: block
                .get_attribute("data-block")?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?,
            from: u32::try_from(from).ok()?,
            to: u32::try_from(to).ok()?,
            quote: quote.to_owned(),
        },
        top: shown.bottom() - within.top() + 6.0,
        left: (shown.right() - within.left()).max(0.0),
    })
}

fn element_of(node: &Node) -> Option<Element> {
    match node.dyn_ref::<Element>() {
        Some(element) => Some(element.clone()),
        None => node.parent_element(),
    }
}

/// The last line the selection covers, below which the offer stands.
fn last_line_of(range: &Range) -> Option<web_sys::DomRect> {
    let lines = range.get_client_rects()?;
    let count = lines.length();

    lines.get(count.checked_sub(1)?)
}
