use std::time::Duration;

use leptos::html::Div;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::{HtmlDivElement, KeyboardEvent, Node};

use crate::outline::model::{Section, SectionId};
use crate::speech;
use crate::writing::beginnings::Pending;
use crate::writing::desk::WritingDesk;
use crate::writing::question::Question;
use crate::writing::walk::{Stop, Towards};

const SAVE_AFTER: Duration = Duration::from_millis(700);

const UNTITLED: &str = "heading-untitled";

const FIRST: &str = "heading-first";

const NEXT: &str = "heading-next";

pub fn level_of(depth: usize) -> usize {
    depth.min(2) + 2
}

pub fn nest(section: SectionId, desk: WritingDesk) {
    if desk.structure.can_nest(&section) {
        desk.walk.arrive_when_drawn(Stop::Heading(section.clone()));
        desk.structure.nest(section);
    }
}

pub fn lift(section: SectionId, desk: WritingDesk) {
    if desk.structure.can_lift(&section) {
        desk.walk.arrive_when_drawn(Stop::Heading(section.clone()));
        desk.structure.lift(section);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptTitle {
    saved: StoredValue<String>,
    basis: StoredValue<String>,
}

impl KeptTitle {
    pub fn take(self, theirs: String) {
        _ = self.saved.try_set_value(theirs.clone());
        _ = self.basis.try_set_value(theirs);
    }

    pub fn keep(self, mine: String, theirs: String) {
        _ = self.saved.try_set_value(mine);
        _ = self.basis.try_set_value(theirs);
    }
}

pub fn section_heading(depth: Memo<usize>, section: Section, desk: WritingDesk) -> impl IntoView {
    SectionHeading::of(section, desk).view(depth)
}

/// The heading of a section in the flow, where its title is written.
/// Built once, it saves the title a while after the last key, or when left, and takes in a title told
/// meanwhile; where both changed, it asks which to keep. Tab nests or lifts the section.
#[derive(Clone, Copy)]
struct SectionHeading {
    id: StoredValue<SectionId>,
    desk: WritingDesk,
    host: NodeRef<Div>,
    /// The title shown first: the section's own, or the words carried into a section just begun.
    written: StoredValue<String>,
    kept: KeptTitle,
    /// The save waiting for the typing to pause, if one waits.
    waiting: StoredValue<Option<TimeoutHandle>>,
    /// The title last told, by the server or by the author's own save.
    heard: StoredValue<String>,
}

/// What saving a title comes to, from what was saved, what it was based on, and what is written and told.
#[derive(Debug, PartialEq, Eq)]
enum Saved {
    /// Someone else changed it, and nothing of the author's is lost by taking theirs.
    TheirsTaken,
    /// Someone else changed it, and the author wrote something else: which to keep is asked.
    AskedWhich,
    /// The author changed it alone.
    Retitled,
    Unchanged,
}

impl SectionHeading {
    fn of(section: Section, desk: WritingDesk) -> Self {
        let host = NodeRef::new();
        let written = match section.title.as_str() {
            "" if desk.beginnings.takes_focus(&section.id) => {
                let carried = desk.beginnings.section_words();
                focus_when_mounted(host);

                carried
            }
            titled => titled.to_owned(),
        };
        let heading = Self {
            id: StoredValue::new(section.id),
            desk,
            host,
            kept: KeptTitle {
                saved: StoredValue::new(written.trim().to_owned()),
                basis: StoredValue::new(section.title.clone()),
            },
            written: StoredValue::new(written),
            waiting: StoredValue::new(None),
            heard: StoredValue::new(section.title),
        };
        heading.take_in_what_is_told();
        heading.be_walked_through();

        heading
    }

    /// Takes in a title told meanwhile, unless the author is still writing it.
    fn take_in_what_is_told(self) {
        Effect::new(move || {
            let told = self.id.with_value(|id| self.desk.structure.title_of(id));
            let (Some(title), Some(shown)) = (told, self.host.get()) else {
                return;
            };
            if self.heard.with_value(|before| before == &title) {
                return;
            }
            self.heard.set_value(title.clone());
            if self.kept.saved.with_value(|saved| saved == &title) {
                self.kept.basis.set_value(title);
                return;
            }
            let editing = shown.matches(":focus").unwrap_or(false)
                || self.waiting.with_value(Option::is_some);
            if !editing {
                self.kept.take(title.clone());
                shown.set_text_content(Some(&title));
            }
        });
    }

    /// The heading is a stop on the walk through the book while it is drawn; a save still waiting ends with it.
    fn be_walked_through(self) {
        let stop = Stop::Heading(self.id.get_value());
        let gone = stop.clone();
        Effect::new(move || {
            if let Some(shown) = self.host.get() {
                self.desk.walk.line_at(stop.clone(), (*shown).clone());
            }
        });
        on_cleanup(move || {
            self.desk.walk.line_gone(&gone);
            if let Some(handle) = self.waiting.get_value() {
                handle.clear();
                self.desk.saving.write_done();
            }
        });
    }

    /// Saves the title as written, or takes or asks about one told meanwhile.
    fn save(self) {
        if let Some(handle) = self.waiting.get_value() {
            handle.clear();
            self.desk.saving.write_done();
        }
        self.waiting.set_value(None);
        let Some(shown) = self.host.get_untracked() else {
            return;
        };
        let mine = shown.text_content().unwrap_or_default().trim().to_owned();
        let theirs = self.heard.get_value();
        let saved = self.kept.saved.with_value(|saved| {
            self.kept
                .basis
                .with_value(|basis| saved_as(basis, saved, &mine, &theirs))
        });
        match saved {
            Saved::TheirsTaken => {
                self.kept.take(theirs.clone());
                shown.set_text_content(Some(&theirs));
            }
            Saved::AskedWhich => self.desk.margin.ask(Question::RenamedMeanwhile {
                section: self.id.get_value(),
                mine,
                theirs,
                kept: self.kept,
            }),
            Saved::Retitled => {
                self.kept.saved.set_value(mine.clone());
                self.desk.structure.retitle(self.id.get_value(), mine);
            }
            Saved::Unchanged => {}
        }
    }

    /// Something typed: the title is saved once the typing pauses.
    fn typed(self) {
        match self.waiting.get_value() {
            Some(handle) => handle.clear(),
            None => self.desk.saving.write_begun(),
        }
        self.waiting
            .set_value(set_timeout(move || self.save(), SAVE_AFTER).ok());
    }

    /// Tab saves and nests the section, or lifts it with Shift; Enter walks on; the arrows walk from the edges.
    fn key_pressed(self, event: &KeyboardEvent) {
        let id = self.id.get_value();
        if event.key() == "Tab" {
            event.prevent_default();
            self.save();
            match event.shift_key() {
                true => lift(id, self.desk),
                false => nest(id, self.desk),
            }

            return;
        }
        if event.key() == "Enter" {
            event.prevent_default();
            if !self
                .desk
                .walk
                .leave(&Stop::Heading(id.clone()), Towards::After)
                && let Some(shown) = self.host.get_untracked()
            {
                let _ = shown.blur();
            }
        }
        walk_on(event, self.host, Stop::Heading(id), self.desk);
    }

    fn view(self, depth: Memo<usize>) -> impl IntoView {
        html::div()
            .class(move || format!("heading level-{}", level_of(depth.get())))
            .role("heading")
            .attr("aria-level", move || level_of(depth.get()).to_string())
            .attr("contenteditable", "plaintext-only")
            .attr("spellcheck", "false")
            .attr("data-placeholder", speech::said(UNTITLED))
            .node_ref(self.host)
            .child(self.written.get_value())
            .on(ev::input, move |_| self.typed())
            .on(ev::blur, move |_| self.save())
            .on(ev::keydown, move |event| self.key_pressed(&event))
    }
}

/// What saving comes to. A title told meanwhile is taken where the author's own is what was saved,
/// or the same as told; otherwise which to keep is asked. Without one, what changed is saved.
fn saved_as(basis: &str, saved: &str, mine: &str, theirs: &str) -> Saved {
    if basis != theirs {
        return match saved == mine || mine == theirs {
            true => Saved::TheirsTaken,
            false => Saved::AskedWhich,
        };
    }
    match saved != mine {
        true => Saved::Retitled,
        false => Saved::Unchanged,
    }
}
pub fn walk_on(event: &KeyboardEvent, host: NodeRef<Div>, from: Stop, desk: WritingDesk) {
    let Some(shown) = host.get_untracked() else {
        return;
    };
    let (at_start, at_end) = caret_at_edges(&shown);
    let towards = match event.key().as_str() {
        "ArrowUp" => Towards::Before,
        "ArrowDown" => Towards::After,
        "ArrowLeft" if at_start => Towards::Before,
        "ArrowRight" if at_end => Towards::After,
        _ => return,
    };

    if desk.walk.leave(&from, towards) {
        event.prevent_default();
    }
}

fn caret_at_edges(shown: &HtmlDivElement) -> (bool, bool) {
    let Some(chosen) = window().get_selection().ok().flatten() else {
        return (false, false);
    };
    if !chosen.is_collapsed() {
        return (false, false);
    }
    let Some(at) = chosen.focus_node() else {
        return (false, false);
    };
    let offset = chosen.focus_offset();
    let whole = shown
        .text_content()
        .unwrap_or_default()
        .encode_utf16()
        .count() as u32;
    let own: &Node = shown;

    if at.is_same_node(Some(own)) {
        return (offset == 0, whole == 0 || offset > 0);
    }

    (offset == 0, offset >= whole)
}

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
            focus_when_mounted(heading.host);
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

    fn left(self) {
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
        let level = level_of(depth);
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

fn focus_when_mounted(host: NodeRef<Div>) {
    Effect::new(move || {
        let Some(shown) = host.get() else {
            return;
        };
        let _ = shown.focus();

        if let Some(chosen) = window().get_selection().ok().flatten() {
            let _ = chosen.select_all_children(&shown);
            let _ = chosen.collapse_to_end();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_changed_by_the_author_alone_is_saved() {
        // expect: a changed title is saved
        assert_eq!(saved_as("Dawn", "Dawn", "Dusk", "Dawn"), Saved::Retitled);
        // and: an unchanged one is not
        assert_eq!(saved_as("Dawn", "Dawn", "Dawn", "Dawn"), Saved::Unchanged);
    }

    #[test]
    fn a_title_told_meanwhile_is_taken_where_nothing_of_the_author_is_lost() {
        // expect: the author wrote nothing new
        assert_eq!(saved_as("Dawn", "Dawn", "Dawn", "Noon"), Saved::TheirsTaken);
        // and: the author wrote the same as told
        assert_eq!(saved_as("Dawn", "Dawn", "Noon", "Noon"), Saved::TheirsTaken);
    }

    #[test]
    fn which_title_to_keep_is_asked_where_both_changed_it() {
        // expect:
        assert_eq!(saved_as("Dawn", "Dawn", "Dusk", "Noon"), Saved::AskedWhich);
    }
}
