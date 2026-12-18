use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use serde::Deserialize;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::icons;
use crate::icons::Icon;
use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::speech;
use crate::writing::desk::WritingDesk;

/// Where a selection is and how it is formatted, as the editor tells it.
/// The places are in pixels, measured from the scene's row: the top of the selection, its bottom, and its middle across.
/// `link` is the address the whole selection links to, if it is all one link.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Selected {
    above: f64,
    below: f64,
    across: f64,
    bold: bool,
    italic: bool,
    link: Option<String>,
    #[serde(default)]
    figure: Option<String>,
    #[serde(default)]
    empty_line: bool,
}

/// Which scene has text selected, and how, so its row can show the formatting toolbar.
/// While a link is being set, the toolbar shows a field for its address instead of its buttons.
#[derive(Clone, Copy)]
pub struct Formatting {
    shown: RwSignal<Option<(SceneId, Selected)>>,
    linking: RwSignal<bool>,
    refused: RwSignal<bool>,
}

impl Formatting {
    pub fn nothing() -> Self {
        Self {
            shown: RwSignal::new(None),
            linking: RwSignal::new(false),
            refused: RwSignal::new(false),
        }
    }

    /// Takes in what a scene's editor tells about its selection.
    /// Nothing told, or nothing readable, means no text is selected any more.
    pub fn told(self, scene: &SceneId, told: &str) {
        match serde_json::from_str::<Selected>(told) {
            Ok(selected) => self.shown.set(Some((scene.clone(), selected))),
            Err(_) => self.let_go_of(scene),
        }
    }

    /// Hides the toolbar if it is shown for the given scene.
    pub fn let_go_of(self, scene: &SceneId) {
        if self
            .shown
            .with_untracked(|shown| shown.as_ref().is_some_and(|(at, _)| at == scene))
        {
            self.shown.set(None);
            self.linking.set(false);
            self.refused.set(false);
        }
    }

    /// Shows the field for a link's address, as Ctrl+K asks in the text.
    pub fn link_asked(self, scene: &SceneId) {
        if self.in_scene_untracked(scene) {
            self.refused.set(false);
            self.linking.set(true);
        }
    }

    fn in_scene_untracked(self, scene: &SceneId) -> bool {
        self.shown
            .with_untracked(|shown| shown.as_ref().is_some_and(|(at, _)| at == scene))
    }

    fn in_scene(self, scene: &SceneId) -> Option<Selected> {
        self.shown.with(|shown| {
            shown
                .as_ref()
                .filter(|(at, _)| at == scene)
                .map(|(_, selected)| selected.clone())
        })
    }

    fn is_linking(self) -> bool {
        self.linking.get()
    }

    /// Shows the field for a link's address, as the toolbar's button asks.
    fn ask_for_a_link(self) {
        self.refused.set(false);
        self.linking.set(true);
    }

    /// The address typed is not one a link may lead to; the field says so.
    fn refuse_the_link(self) {
        self.refused.set(true);
    }

    fn link_refused(self) -> bool {
        self.refused.get()
    }

    fn done_linking(self) {
        self.linking.set(false);
        self.refused.set(false);
    }
}

/// Moves the keyboard into the toolbar of the scene, on its first button.
pub fn reached(scene: &SceneId) {
    if let Some(first) = document()
        .query_selector(&format!(
            "[data-scene-row=\"{scene}\"] :is(.formatting, .adding) button"
        ))
        .ok()
        .flatten()
        .and_then(|found| found.dyn_into::<HtmlElement>().ok())
    {
        let _ = first.focus();
    }
}

/// The toolbar shown over text selected in a scene: bold, italic, quotation marks, a link, and removing formatting.
/// It stands above the selection, or below it on a touch screen, where the browser shows its own menu above.
/// Pressing a button keeps the text focused. From the keyboard it is reached with Alt+F10,
/// the arrow keys move between its buttons, and Escape goes back to the text.
pub fn toolbar(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let scene = StoredValue::new(scene);

    move || {
        let selected = scene.with_value(|scene| desk.formatting.in_scene(scene))?;
        let linking = desk.formatting.is_linking();
        let placed = placed_at(&selected);
        if let Some(size) = selected.figure.clone() {
            return Some(figure_buttons(scene, size, placed, desk).into_any());
        }
        if selected.empty_line {
            return Some(adding(scene, placed, desk).into_any());
        }

        Some(
            html::div()
                .class("formatting")
                .role("toolbar")
                .attr("aria-label", move || speech::say("formatting"))
                .style(placed)
                .child(match linking {
                    true => link_field(scene, selected.link.clone(), desk).into_any(),
                    false => buttons(scene, &selected, desk).into_any(),
                })
                .into_any(),
        )
    }
}

/// Where a toolbar stands over a selection, as its style tells it.
fn placed_at(selected: &Selected) -> String {
    format!(
        "--above: {}px; --below: {}px; --across: {}px",
        selected.above, selected.below, selected.across
    )
}

/// The toolbar shown over a chosen image: its size, small, medium or the full width, and removing it.
fn figure_buttons(
    scene: StoredValue<SceneId>,
    size: String,
    placed: String,
    desk: WritingDesk,
) -> impl IntoView {
    let sized = move |named: &'static str, label: &'static str| {
        html::button()
            .r#type("button")
            .class("sized")
            .attr("aria-pressed", (size == named).to_string())
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| {
                scene.with_value(|scene| {
                    _ = desk
                        .editors
                        .told(scene, |editor| editor.set_figure_size(named))
                })
            })
            .child(speech::said(label))
    };

    html::div()
        .class("formatting figure-sizes")
        .role("toolbar")
        .attr("aria-label", move || speech::say("figure-toolbar"))
        .style(placed)
        .child((
            sized("small", "figure-small"),
            sized("medium", "figure-medium"),
            sized("full", "figure-full"),
            html::button()
                .r#type("button")
                .attr("aria-label", move || speech::say("figure-remove"))
                .attr("title", move || speech::say("figure-remove"))
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| {
                    scene.with_value(|scene| {
                        _ = desk.editors.told(scene, ProseEditor::remove_figure)
                    })
                })
                .child(icons::mark(Icon::Trash)),
        ))
}

/// The "+" at the start of an empty line, offering what can be put there: for now an image.
/// It is left out of the Tab order, so Tab still leaves the scene; Alt+F10 reaches it, as it does the toolbar.
/// Choosing an image opens the dialog for images, and the image chosen goes where the line is.
fn adding(scene: StoredValue<SceneId>, placed: String, desk: WritingDesk) -> impl IntoView {
    let open = RwSignal::new(false);

    html::div()
        .class("adding")
        .style(placed)
        .on(ev::keydown, move |event| {
            if event.key() == "Escape" {
                event.prevent_default();
                event.stop_propagation();
                if open.get_untracked() {
                    open.set(false);
                } else {
                    back_to_the_text(scene, desk);
                }
            }
        })
        .child((
            html::button()
                .r#type("button")
                .class("add")
                .attr("aria-label", move || speech::say("adding-insert"))
                .attr("title", move || speech::say("adding-insert"))
                .attr("aria-haspopup", "menu")
                .attr("tabindex", "-1")
                .attr("aria-expanded", move || open.get().to_string())
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| open.update(|open| *open = !*open))
                .child(icons::mark(Icon::Plus)),
            move || open.get().then(|| adding_menu(scene, open, desk)),
        ))
}

fn adding_menu(
    scene: StoredValue<SceneId>,
    open: RwSignal<bool>,
    desk: WritingDesk,
) -> impl IntoView {
    html::div().class("menu").role("menu").child(
        html::button()
            .r#type("button")
            .role("menuitem")
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| {
                open.set(false);
                let scene = scene.get_value();
                if let Some(ticket) = desk.editors.told(&scene, ProseEditor::asked_for_image) {
                    desk.image_choice.ask(scene, ticket);
                }
            })
            .child(speech::said("adding-image")),
    )
}

fn back_to_the_text(scene: StoredValue<SceneId>, desk: WritingDesk) {
    scene.with_value(|scene| desk.editors.told(scene, ProseEditor::focus));
}

fn buttons(
    scene: StoredValue<SceneId>,
    selected: &Selected,
    desk: WritingDesk,
) -> impl IntoView + use<> {
    html::div()
        .class("formatting-buttons")
        .on(ev::keydown, move |event| {
            key_in_the_toolbar(&event, scene, desk)
        })
        .child((
            format_button(
                Icon::Bold,
                "formatting-bold",
                Some(selected.bold),
                scene,
                ProseEditor::toggle_bold,
                desk,
            ),
            format_button(
                Icon::Italic,
                "formatting-italic",
                Some(selected.italic),
                scene,
                ProseEditor::toggle_italic,
                desk,
            ),
            format_button(
                Icon::Quote,
                "formatting-quote",
                None,
                scene,
                ProseEditor::quote_selection,
                desk,
            ),
            html::button()
                .r#type("button")
                .attr("aria-label", move || speech::say("formatting-link"))
                .attr("title", move || speech::say("formatting-link"))
                .attr("aria-pressed", selected.link.is_some().to_string())
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| desk.formatting.ask_for_a_link())
                .child(icons::mark(Icon::Link)),
            format_button(
                Icon::ClearFormatting,
                "formatting-clear",
                None,
                scene,
                ProseEditor::clear_formatting,
                desk,
            ),
        ))
}

/// Escape goes back to the text; the arrows move between the buttons.
fn key_in_the_toolbar(event: &ev::KeyboardEvent, scene: StoredValue<SceneId>, desk: WritingDesk) {
    let key = event.key();
    if key == "Escape" {
        event.prevent_default();
        event.stop_propagation();
        back_to_the_text(scene, desk);
        return;
    }
    let step: i32 = match key.as_str() {
        "ArrowRight" => 1,
        "ArrowLeft" => -1,
        _ => return,
    };
    event.prevent_default();
    event.stop_propagation();
    moved_within(event, step);
}

/// A button that formats the selection, pressed where the whole selection is formatted so.
fn format_button(
    icon: Icon,
    label: &'static str,
    pressed: Option<bool>,
    scene: StoredValue<SceneId>,
    act: fn(&ProseEditor),
    desk: WritingDesk,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-label", move || speech::say(label))
        .attr("title", move || speech::say(label))
        .attr("aria-pressed", pressed.map(|pressed| pressed.to_string()))
        .on(ev::pointerdown, |event| event.prevent_default())
        .on(ev::click, move |_| {
            scene.with_value(|scene| _ = desk.editors.told(scene, act))
        })
        .child(icons::mark(icon))
}

/// The field for a link's address, shown in the toolbar in place of its buttons.
/// An address without a scheme is taken as a web address, or as an email address if it looks like one.
/// Only web and email addresses are taken; anything else is refused and says so.
fn link_field(
    scene: StoredValue<SceneId>,
    held: Option<String>,
    desk: WritingDesk,
) -> impl IntoView {
    let address = RwSignal::new(held.clone().unwrap_or_default());
    let going_back = move || {
        desk.formatting.done_linking();
        back_to_the_text(scene, desk);
    };

    html::form()
        .class("linking")
        .on(ev::submit, move |event| {
            event.prevent_default();
            let typed = address.get_untracked();
            let set = scene
                .with_value(|scene| desk.editors.told(scene, |editor| editor.set_link(&typed)));
            match set == Some(true) {
                true => going_back(),
                false => desk.formatting.refuse_the_link(),
            }
        })
        .on(ev::keydown, move |event| {
            if event.key() == "Escape" {
                event.prevent_default();
                event.stop_propagation();
                going_back();
            }
        })
        .child((
            address_field(address),
            html::button()
                .r#type("submit")
                .child(speech::said("formatting-link-set")),
            held.is_some().then(|| {
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| {
                        scene
                            .with_value(|scene| desk.editors.told(scene, ProseEditor::remove_link));
                        going_back();
                    })
                    .child(speech::said("formatting-link-remove"))
            }),
            move || {
                desk.formatting.link_refused().then(|| {
                    html::p()
                        .class("refused")
                        .role("alert")
                        .child(speech::said("formatting-link-refused"))
                })
            },
        ))
}

fn address_field(address: RwSignal<String>) -> impl IntoView {
    let field = NodeRef::<html::Input>::new();
    field.on_load(|input| _ = input.focus());

    html::input()
        .node_ref(field)
        .r#type("text")
        .attr("inputmode", "url")
        .attr("aria-label", move || speech::say("formatting-link-address"))
        .attr("placeholder", move || {
            speech::say("formatting-link-address")
        })
        .prop("value", move || address.get())
        .on(ev::input, move |event| {
            address.set(event_target_value(&event))
        })
}

// Moves the focus to the next or the previous button of the toolbar, going round at its ends.
fn moved_within(event: &ev::KeyboardEvent, step: i32) {
    let Some(bar) = event
        .current_target()
        .and_then(|target| target.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    let Ok(buttons) = bar.query_selector_all("button") else {
        return;
    };
    let count = buttons.length() as i32;
    if count == 0 {
        return;
    }
    let focused = document().active_element();
    let at = (0..count)
        .find(|nth| {
            buttons
                .item(*nth as u32)
                .is_some_and(|button| Some(button) == focused.clone().map(Into::into))
        })
        .unwrap_or(0);
    let next = (at + step).rem_euclid(count);
    if let Some(button) = buttons
        .item(next as u32)
        .and_then(|button| button.dyn_into::<HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}
