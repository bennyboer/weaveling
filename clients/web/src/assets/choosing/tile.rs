use leptos::html::Button;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::assets::choosing::image_choice::ImageChoice;
use crate::assets::choosing::model::Offered;
use crate::assets::choosing::offered;
use crate::assets::model::AssetId;
use crate::assets::service;
use crate::shared::components::image;
use crate::shared::networking::problem;

/// The width the assets are fetched at to be offered as small tiles.
const OFFERED_WIDE: u32 = 384;

/// An asset offered in the grid: chosen by a click, and deleted from it after asking,
/// where the account may delete it.
#[derive(Clone, Copy)]
pub(super) struct Tile {
    image: StoredValue<Offered>,
    choice: ImageChoice,
    may_delete: bool,
    offered: NodeRef<Button>,
}

impl Tile {
    pub(super) fn of(image: Offered, choice: ImageChoice) -> Self {
        Self {
            may_delete: choice.may_delete(&image),
            image: StoredValue::new(image),
            choice,
            offered: NodeRef::new(),
        }
    }

    fn id(self) -> AssetId {
        self.image.with_value(|image| image.id.clone())
    }

    pub(super) fn view(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);

        html::li().class("offered").child((
            self.chosen_by_a_click(),
            self.may_delete.then(|| {
                html::button()
                    .r#type("button")
                    .class("tile-remove")
                    .attr("aria-label", move || speech.say("image-choice-delete"))
                    .on(ev::click, move |_| choice.ask_about_deleting(self.id()))
                    .child("×")
            }),
            move || {
                self.image
                    .with_value(|image| choice.asks_about_deleting(&image.id))
                    .then(|| self.asking())
            },
        ))
    }

    /// The image itself, chosen by a click, with a note while it is copied in or why it could not be.
    fn chosen_by_a_click(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);
        let (label, source) = self.image.with_value(|image| {
            (
                offered::described(image, speech),
                service::content(image.id.as_str(), OFFERED_WIDE),
            )
        });

        html::button()
            .node_ref(self.offered)
            .r#type("button")
            .class("image-offered")
            .attr("aria-label", label.clone())
            .attr("title", label)
            .attr("aria-busy", move || {
                self.image.with_value(|image| choice.busy_on(image))
            })
            .on(ev::click, move |_| choice.choose(self.image.get_value()))
            .child((
                image::of(source).lazy().shown(),
                move || {
                    self.image
                        .with_value(|image| choice.copying_in(image))
                        .then(|| {
                            html::span()
                                .class("tile-note")
                                .child(move || speech.say("image-copying"))
                        })
                },
                move || {
                    self.image
                        .with_value(|image| choice.copy_refused_for(&image.id))
                        .map(|failure| {
                            html::span()
                                .class("tile-note refused")
                                .role("alert")
                                .child(problem::worded(&failure, speech))
                        })
                },
            ))
    }

    /// What asks whether to delete the asset, its confirming button taking the focus.
    fn asking(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);
        let confirm: NodeRef<Button> = NodeRef::new();
        Effect::new(move || {
            if let Some(confirm) = confirm.get() {
                let _ = confirm.focus();
            }
        });

        html::div()
            .class("tile-asking")
            .role("group")
            .attr("aria-label", move || {
                speech.say("image-choice-delete-asking")
            })
            .child((
                html::span().child(move || speech.say("image-choice-delete-asking")),
                html::button()
                    .node_ref(confirm)
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| choice.delete(self.image.get_value()))
                    .child(move || speech.say("image-choice-delete-confirm")),
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| {
                        choice.keep();
                        if let Some(offered) = self.offered.get_untracked() {
                            let _ = offered.focus();
                        }
                    })
                    .child(move || speech.say("image-choice-delete-keep")),
            ))
    }
}

/// Moves the focus to the tile now at a place in the grid, or the last one, or to uploading a new image.
pub(super) fn focus_tile_at(at: usize) {
    _ = request_animation_frame(move || {
        let tiles = document()
            .query_selector_all(".dialog.image-choice .image-offered")
            .ok();
        let tile = tiles.and_then(|tiles| match tiles.length() {
            0 => None,
            many => tiles.get((at as u32).min(many - 1)),
        });
        let focused = tile.or_else(|| {
            document()
                .query_selector(".dialog.image-choice .upload-new")
                .ok()
                .flatten()
                .map(Into::into)
        });
        if let Some(focused) = focused.and_then(|focused| focused.dyn_into::<HtmlElement>().ok()) {
            let _ = focused.focus();
        }
    });
}
