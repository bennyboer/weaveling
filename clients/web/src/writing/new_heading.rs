use leptos::html::Div;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::KeyboardEvent;

use crate::outline::model::SectionId;
use crate::speech;
use crate::writing::beginnings::Pending;
use crate::writing::desk::WritingDesk;
use crate::writing::heading;
use crate::writing::walk::Towards;

const FIRST: &str = "heading-first";

const NEXT: &str = "heading-next";

pub fn first_heading(desk: WritingDesk) -> impl IntoView {
    NewHeading::after(None, desk).view(0)
}

pub fn pending_heading(after: SectionId, depth: usize, desk: WritingDesk) -> impl IntoView {
    NewHeading::after(Some(after), desk).view(depth)
}

/// The heading a new section begins on: the book's first, or one after a section.
/// Typing begins the section and carries the words into it; left empty, the pending one is dropped.
#[derive(Clone, Copy)]
struct NewHeading {
    after: StoredValue<Option<SectionId>>,
    desk: WritingDesk,
    host: NodeRef<Div>,
}

impl NewHeading {
    fn after(after: Option<SectionId>, desk: WritingDesk) -> Self {
        let heading = Self {
            after: StoredValue::new(after),
            desk,
            host: NodeRef::new(),
        };
        if heading.pending().is_some() {
            heading::focus_when_mounted(heading.host);
        }

        heading
    }

    fn pending(self) -> Option<Pending> {
        self.after
            .get_value()
            .map(|after| Pending::Section { after })
    }

    fn typed(self) {
        if let Some(shown) = self.host.get_untracked() {
            self.desk
                .beginnings
                .section_words_are(shown.text_content().unwrap_or_default());
        }
        self.desk.beginnings.begin_section(self.after.get_value());
    }

    /// Left empty, the pending section is dropped.
    /// Once typing began the section, the heading is replaced and its own values are gone,
    /// so a focus it loses only then has nothing left to drop.
    fn left(self) {
        if self.after.is_disposed() {
            return;
        }
        let empty = self
            .host
            .get_untracked()
            .is_none_or(|shown| shown.text_content().unwrap_or_default().is_empty());
        if let (true, Some(pending)) = (empty, self.pending()) {
            self.desk.beginnings.drop_pending(&pending);
        }
    }

    /// Enter does nothing yet; the arrows walk on from the end of the section it follows.
    fn key_pressed(self, event: &KeyboardEvent) {
        if event.key() == "Enter" {
            event.prevent_default();
        }
        let Some(after) = self.after.get_value() else {
            return;
        };
        let towards = match event.key().as_str() {
            "ArrowUp" => Towards::Before,
            "ArrowDown" => Towards::After,
            _ => return,
        };
        let walk = self.desk.walk;
        let Some(last) = self
            .desk
            .structure
            .end_of_block(&after)
            .and_then(|end| walk.last_stop_in(&end))
        else {
            return;
        };
        let moved = match towards {
            Towards::Before => walk.arrive(&last, Towards::Before),
            Towards::After => walk.leave(&last, Towards::After),
        };
        if moved {
            event.prevent_default();
        }
    }

    fn view(self, depth: usize) -> impl IntoView {
        let level = heading::level_of(depth);
        let placeholder = match self.after.with_value(Option::is_some) {
            true => NEXT,
            false => FIRST,
        };

        html::div()
            .class(format!("heading level-{level} new"))
            .role("heading")
            .attr("aria-level", level.to_string())
            .attr("contenteditable", "plaintext-only")
            .attr("spellcheck", "false")
            .attr("data-placeholder", speech::said(placeholder))
            .node_ref(self.host)
            .on(ev::input, move |_| self.typed())
            .on(ev::blur, move |_| self.left())
            .on(ev::keydown, move |event| self.key_pressed(&event))
    }
}
