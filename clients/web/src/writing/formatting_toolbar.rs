use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::formatting::Selected;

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
/// It is scrolled into sight as it shows, since a tall image can push it past the window's edge.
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
                        .with_editor(scene, |editor| editor.set_figure_size(named))
                })
            })
            .child(speech::said(label))
    };

    let bar: NodeRef<html::Div> = NodeRef::new();
    bar.on_load(|bar| {
        let nearby = ScrollIntoViewOptions::new();
        nearby.set_block(ScrollLogicalPosition::Nearest);
        bar.scroll_into_view_with_scroll_into_view_options(&nearby);
    });

    html::div()
        .node_ref(bar)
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
                        _ = desk.editors.with_editor(scene, ProseEditor::remove_figure)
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
    let toward_the_start = RwSignal::new(false);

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
                .on(ev::click, move |event| {
                    toward_the_start.set(crate::writing::formatting_toolbar::in_the_right_half(
                        &event,
                    ));
                    open.update(|open| *open = !*open);
                })
                .child(icons::mark(Icon::Plus)),
            move || {
                open.get()
                    .then(|| adding_menu(scene, open, desk, toward_the_start.get_untracked()))
            },
        ))
}

fn adding_menu(
    scene: StoredValue<SceneId>,
    open: RwSignal<bool>,
    desk: WritingDesk,
    toward_the_start: bool,
) -> impl IntoView {
    html::div()
        .class(crate::writing::formatting_toolbar::menu_class(
            toward_the_start,
        ))
        .role("menu")
        .child(
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| {
                    open.set(false);
                    let scene = scene.get_value();
                    if let Some(ticket) = desk
                        .editors
                        .with_editor(&scene, ProseEditor::asked_for_image)
                    {
                        desk.image_choice.ask(scene, ticket);
                    }
                })
                .child(speech::said("adding-image")),
        )
}

/// Whether a "+" was pressed in the right half of the window, so that its menu opens toward the start
/// of the line instead of past the window's edge.
pub(super) fn in_the_right_half(event: &ev::MouseEvent) -> bool {
    let Some(pressed) = event
        .current_target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return false;
    };
    let shown = pressed.get_bounding_client_rect();
    let wide = window()
        .inner_width()
        .ok()
        .and_then(|wide| wide.as_f64())
        .unwrap_or(f64::MAX);

    shown.left() + shown.width() / 2.0 > wide / 2.0
}

/// The class of the menu of a "+", opening toward the start of the line where `toward_the_start`.
pub(super) fn menu_class(toward_the_start: bool) -> &'static str {
    if toward_the_start {
        "menu toward-the-start"
    } else {
        "menu"
    }
}

fn back_to_the_text(scene: StoredValue<SceneId>, desk: WritingDesk) {
    scene.with_value(|scene| desk.editors.with_editor(scene, ProseEditor::focus));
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
            FormatButton {
                icon: Icon::Bold,
                label: "formatting-bold",
                pressed: Some(selected.bold),
                act: ProseEditor::toggle_bold,
            }
            .view(scene, desk),
            FormatButton {
                icon: Icon::Italic,
                label: "formatting-italic",
                pressed: Some(selected.italic),
                act: ProseEditor::toggle_italic,
            }
            .view(scene, desk),
            FormatButton {
                icon: Icon::Quote,
                label: "formatting-quote",
                pressed: None,
                act: ProseEditor::quote_selection,
            }
            .view(scene, desk),
            html::button()
                .r#type("button")
                .attr("aria-label", move || speech::say("formatting-link"))
                .attr("title", move || speech::say("formatting-link"))
                .attr("aria-pressed", selected.link.is_some().to_string())
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| desk.formatting.ask_for_a_link())
                .child(icons::mark(Icon::Link)),
            html::button()
                .r#type("button")
                .class("commenting")
                .attr("aria-label", move || speech::say("comments-comment"))
                .attr("aria-keyshortcuts", "Control+Alt+M")
                .attr("title", move || speech::say("formatting-comment"))
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| {
                    scene.with_value(|scene| {
                        crate::writing::commenting::begin_on_the_passage(scene, desk)
                    })
                })
                .child(icons::mark(Icon::Comment)),
            FormatButton {
                icon: Icon::ClearFormatting,
                label: "formatting-clear",
                pressed: None,
                act: ProseEditor::clear_formatting,
            }
            .view(scene, desk),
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
#[derive(Clone, Copy)]
struct FormatButton {
    icon: Icon,
    /// The text that names the button, read out and shown as its title.
    label: &'static str,
    /// Whether the whole selection is formatted so, where the button tells it.
    pressed: Option<bool>,
    /// What the button tells the editor to do.
    act: fn(&ProseEditor),
}

impl FormatButton {
    fn view(self, scene: StoredValue<SceneId>, desk: WritingDesk) -> impl IntoView {
        let Self {
            icon,
            label,
            pressed,
            act,
        } = self;

        html::button()
            .r#type("button")
            .attr("aria-label", move || speech::say(label))
            .attr("title", move || speech::say(label))
            .attr("aria-pressed", pressed.map(|pressed| pressed.to_string()))
            .on(ev::pointerdown, |event| event.prevent_default())
            .on(ev::click, move |_| {
                scene.with_value(|scene| _ = desk.editors.with_editor(scene, act))
            })
            .child(icons::mark(icon))
    }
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
            let set = scene.with_value(|scene| {
                desk.editors
                    .with_editor(scene, |editor| editor.set_link(&typed))
            });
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
                        scene.with_value(|scene| {
                            desk.editors.with_editor(scene, ProseEditor::remove_link)
                        });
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

/// Moves the focus to the next or the previous button of the toolbar, going round at its ends.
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
