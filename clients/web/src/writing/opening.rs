use leptos::html::{Div, Span};
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, EventTarget, File, FileList, FocusEvent, HtmlElement, KeyboardEvent, Node};

use crate::icons;
use crate::icons::Icon;
use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::speech;
use crate::writing::beginnings::{CarriedImage, Pending};
use crate::writing::desk::WritingDesk;
use crate::writing::heading;
use crate::writing::walk::{Stop, Towards};

const INVITATION: &str = "scene-invitation";

const NEXT: &str = "scene-next";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Opening,
    After(SceneId),
    First,
}

pub fn opening(section: SectionId, desk: WritingDesk) -> impl IntoView {
    OpeningLine::of(section, Line::Opening, desk).view()
}

pub fn pending_scene(section: SectionId, after: SceneId, desk: WritingDesk) -> impl IntoView {
    OpeningLine::of(section, Line::After(after), desk).view()
}

pub fn pending_first_scene(section: SectionId, desk: WritingDesk) -> impl IntoView {
    OpeningLine::of(section, Line::First, desk).view()
}

/// The line a new scene begins on, until something is typed or given there.
/// Typing begins the scene and carries the words into it. Image files pasted or dropped there begin it too,
/// and are uploaded into it. While the author is at the empty line, having clicked or pressed a key there,
/// and not merely had it focused by the view, a "+" at the end of its placeholder
/// offers an image, chosen in the dialog for images, to begin the scene with.
#[derive(Clone, Copy)]
struct OpeningLine {
    section: StoredValue<SectionId>,
    line: StoredValue<Line>,
    desk: WritingDesk,
    host: NodeRef<Div>,
    around: NodeRef<Div>,
    measured: NodeRef<Span>,
    /// Whether the author is at the line, having clicked or pressed a key there.
    attended: RwSignal<bool>,
    empty: RwSignal<bool>,
}

impl OpeningLine {
    fn of(section: SectionId, line: Line, desk: WritingDesk) -> Self {
        let opening = Self {
            section: StoredValue::new(section),
            line: StoredValue::new(line),
            desk,
            host: NodeRef::new(),
            around: NodeRef::new(),
            measured: NodeRef::new(),
            attended: RwSignal::new(false),
            empty: RwSignal::new(true),
        };
        match opening.pending() {
            Some(_) => focus_when_mounted(opening.host),
            None => opening.be_walked_through(),
        }

        opening
    }

    /// The line under a section's last scene is a stop on the walk through the book while it is drawn.
    fn be_walked_through(self) {
        let stop = self.stop();
        let gone = stop.clone();
        Effect::new(move || {
            if let Some(shown) = self.host.get() {
                self.desk.walk.line_at(stop.clone(), (*shown).clone());
            }
        });
        on_cleanup(move || self.desk.walk.line_gone(&gone));
    }

    fn stop(self) -> Stop {
        Stop::Opening(self.section.get_value())
    }

    fn after(self) -> Option<SceneId> {
        self.line.with_value(after_of)
    }

    fn pending(self) -> Option<Pending> {
        self.section
            .with_value(|section| self.line.with_value(|line| pending_of(section, line)))
    }

    fn typed(self) -> String {
        self.host
            .get_untracked()
            .map(|shown| shown.text_content().unwrap_or_default())
            .unwrap_or_default()
    }

    /// Something typed: the words are carried into the scene, which begins.
    fn type_in(self) {
        if self.host.get_untracked().is_some() {
            let typed = self.typed();
            self.empty.set(typed.is_empty());
            self.desk
                .beginnings
                .opening_words_are(self.section.get_value(), typed);
        }
        self.desk
            .beginnings
            .begin_scene(self.section.get_value(), self.after());
    }

    /// Image files given, pasted or dropped, begin the scene, which they are uploaded into.
    /// Whether any were given.
    fn give(self, files: Option<FileList>) -> bool {
        let images: Vec<File> = files
            .map(|files| {
                (0..files.length())
                    .filter_map(|nth| files.get(nth))
                    .filter(|file| file.type_().starts_with("image/"))
                    .collect()
            })
            .unwrap_or_default();
        if images.is_empty() {
            return false;
        }
        let section = self.section.get_value();
        if self.host.get_untracked().is_some() {
            self.desk
                .beginnings
                .opening_words_are(section.clone(), self.typed());
        }
        self.desk
            .beginnings
            .opening_image_given(section.clone(), CarriedImage::Files(images));
        self.desk.beginnings.begin_scene(section, self.after());

        true
    }

    fn within(self, target: Option<EventTarget>) -> bool {
        let Some(around) = self.around.get_untracked() else {
            return false;
        };
        target
            .and_then(|target| target.dyn_into::<Node>().ok())
            .is_some_and(|target| around.contains(Some(&target)))
    }

    /// The line left for somewhere outside it: a pending scene with nothing in it is dropped.
    fn leave(self, event: &FocusEvent) {
        if self.within(event.related_target()) {
            return;
        }
        self.attended.set(false);
        let empty = self.host.get_untracked().is_none() || self.typed().is_empty();
        if let (true, Some(pending)) = (empty, self.pending()) {
            self.desk.beginnings.drop_pending(&pending);
        }
    }

    /// Alt+F10 reaches the "+", Enter begins a section, and the arrows walk on from the line.
    fn key_pressed(self, event: &KeyboardEvent) {
        if event.key() == "F10" && event.alt_key() {
            event.prevent_default();
            self.attended.set(true);
            _ = request_animation_frame(move || self.reach_the_offer());

            return;
        }
        if event.key() == "Enter" {
            event.prevent_default();
            self.section
                .with_value(|section| self.desk.beginnings.start_pending_section_after(section));

            return;
        }
        let anchor = match self.line.get_value() {
            Line::Opening => return heading::walk_on(event, self.host, self.stop(), self.desk),
            Line::After(scene) => Stop::Scene(scene),
            Line::First => Stop::Heading(self.section.get_value()),
        };
        let moved = match event.key().as_str() {
            "ArrowUp" => self.desk.walk.arrive(&anchor, Towards::Before),
            "ArrowDown" => self.desk.walk.leave(&anchor, Towards::After),
            _ => false,
        };
        if moved {
            event.prevent_default();
        }
    }

    fn reach_the_offer(self) {
        if let Some(add) = self
            .around
            .get_untracked()
            .and_then(|around| around.query_selector(".adding button").ok().flatten())
            .and_then(|add| add.dyn_into::<HtmlElement>().ok())
        {
            let _ = add.focus();
        }
    }

    /// Asks for an image to begin the scene with, in the dialog for images.
    fn ask_for_an_image(self) {
        self.desk
            .image_choice
            .ask_for_beginning(self.section.get_value(), self.after());
    }

    fn back_to_the_line(self) {
        if let Some(line) = self.host.get_untracked() {
            let _ = line.focus();
        }
    }

    fn view(self) -> impl IntoView {
        html::div()
            .class("opening-line")
            .node_ref(self.around)
            .child((
                self.text(),
                html::span()
                    .class("opening-measure")
                    .attr("aria-hidden", "true")
                    .node_ref(self.measured)
                    .child(speech::said(INVITATION)),
                move || {
                    (self.attended.get() && self.empty.get())
                        .then(|| Offer::on(self).view(self.placed()))
                },
            ))
    }

    /// Where the new scene's words are typed.
    fn text(self) -> impl IntoView {
        let host = self.host;

        html::div()
            .class("opening")
            .attr("contenteditable", "plaintext-only")
            .attr("role", "textbox")
            .attr("aria-label", speech::said(NEXT))
            .attr("data-placeholder", speech::said(INVITATION))
            .node_ref(host)
            .on(ev::input, move |_| self.type_in())
            .on(ev::paste, move |event| {
                if self.give(event.clipboard_data().and_then(|data| data.files())) {
                    event.prevent_default();
                }
            })
            .on(ev::drop, move |event| {
                if self.give(event.data_transfer().and_then(|data| data.files())) {
                    event.prevent_default();
                }
            })
            .on(ev::focus, move |_| caret_at_the_start(host))
            .on(ev::pointerup, move |_| {
                caret_at_the_start(host);
                self.attended.set(true);
            })
            .on(ev::keyup, move |_| self.attended.set(true))
            .on(ev::blur, move |event| self.leave(&event))
            .on(ev::keydown, move |event| self.key_pressed(&event))
    }

    fn placed(self) -> String {
        placed(
            self.host.get_untracked().map(|line| (*line).clone()),
            self.measured.get_untracked().map(|span| (*span).clone()),
        )
    }
}

/// The scene a line follows, if it follows one.
fn after_of(line: &Line) -> Option<SceneId> {
    match line {
        Line::After(scene) => Some(scene.clone()),
        Line::Opening | Line::First => None,
    }
}

/// The scene a line stands for while nothing is in it; the line under a section's scenes stands for none.
fn pending_of(section: &SectionId, line: &Line) -> Option<Pending> {
    match line {
        Line::Opening => None,
        Line::After(_) | Line::First => Some(Pending::Scene {
            section: section.clone(),
            after: after_of(line),
        }),
    }
}

/// Puts the caret at the start of an empty line.
/// The line holds an invisible marker, and a click or focus may put the caret after it,
/// which shows it at the far end of the line, past the placeholder.
fn caret_at_the_start(host: NodeRef<Div>) {
    let Some(line) = host.get_untracked() else {
        return;
    };
    if line.text_content().unwrap_or_default().is_empty()
        && let Ok(Some(selection)) = window().get_selection()
    {
        let _ = selection.collapse_with_offset(Some(&line), 0);
    }
}

/// Where the "+" stands: after the placeholder, centred on the line, or under it where the line has no room.
fn placed(line: Option<HtmlElement>, measured: Option<HtmlElement>) -> String {
    let (Some(line), Some(measured)) = (line, measured) else {
        return String::new();
    };
    let high = line.offset_height();
    let across = measured.offset_width();

    match across + 48 > line.offset_width() {
        true => format!(
            "--above: {high}px; --below: {}px; --across: -12px",
            high * 2
        ),
        false => format!("--above: 0px; --below: {high}px; --across: {across}px"),
    }
}

/// The "+" on the line a new scene begins on, offering an image to begin it with.
/// It is left out of the Tab order; Alt+F10 reaches it, and Escape goes back to the line.
#[derive(Clone, Copy)]
struct Offer {
    line: OpeningLine,
    open: RwSignal<bool>,
}

impl Offer {
    fn on(line: OpeningLine) -> Self {
        Self {
            line,
            open: RwSignal::new(false),
        }
    }

    /// Escape closes the menu, or goes back to the line once it is closed.
    fn escape(self, event: &KeyboardEvent) {
        if event.key() != "Escape" {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        if self.open.get_untracked() {
            self.open.set(false);
        } else {
            self.line.back_to_the_line();
        }
    }

    /// The focus left the offer: the line is no longer attended unless the focus stayed on it.
    fn left(self, event: &FocusEvent) {
        let left = event
            .related_target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_none_or(|target| target.closest(".opening-line").ok().flatten().is_none());
        if left {
            self.line.attended.set(false);
        }
    }

    fn view(self, placed: String) -> impl IntoView {
        let open = self.open;

        html::div()
            .class("adding")
            .style(placed)
            .on(ev::keydown, move |event| self.escape(&event))
            .on(ev::focusout, move |event| self.left(&event))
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
                move || open.get().then(|| self.menu()),
            ))
    }

    fn menu(self) -> impl IntoView {
        html::div().class("menu").role("menu").child(
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::pointerdown, |event| event.prevent_default())
                .on(ev::click, move |_| {
                    self.open.set(false);
                    self.line.ask_for_an_image();
                })
                .child(speech::said("adding-image")),
        )
    }
}

fn focus_when_mounted(host: NodeRef<Div>) {
    Effect::new(move || {
        if let Some(shown) = host.get() {
            let _ = shown.focus();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_for_a_scene_not_yet_begun_stands_for_a_pending_one() {
        // given:
        let section = SectionId::from("part-one".to_string());
        let scene = SceneId::from("arrival".to_string());

        // expect: the line under a section's scenes stands for none
        assert_eq!(pending_of(&section, &Line::Opening), None);
        // and: the first line of a section stands for its first scene
        assert_eq!(
            pending_of(&section, &Line::First),
            Some(Pending::Scene {
                section: section.clone(),
                after: None,
            })
        );
        // and: a line after a scene stands for the scene after it
        assert_eq!(
            pending_of(&section, &Line::After(scene.clone())),
            Some(Pending::Scene {
                section,
                after: Some(scene),
            })
        );
    }
}
