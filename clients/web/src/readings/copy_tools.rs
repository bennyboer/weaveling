use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::readings::copy_deletion::CopyDeletion;
use crate::readings::copy_extension::CopyExtension;
use crate::readings::copy_renaming::CopyRenaming;
use crate::readings::left_off::Progress;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::switcher;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

const MENU: &str = "copy-tools";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asking {
    Rename,
    Extend,
    Delete,
}

/// What a copy's menu needs to change the copy, where whoever reads it may: its project, the copy and the list it lies in.
#[derive(Clone, Copy)]
pub struct Changing {
    pub slug: StoredValue<String>,
    pub chosen: RwSignal<Option<ListedReadingCopy>>,
    pub copies: LocalResource<Vec<ListedReadingCopy>>,
}

impl Changing {
    /// The reading copy chosen, if it is known yet.
    pub(crate) fn reading_copy(self) -> Option<ReadingCopyId> {
        self.chosen
            .with_untracked(|held| held.as_ref().map(|copy| copy.id.clone()))
    }

    /// The copy as it now stands takes the place of the one held, and the list is read again.
    pub(crate) fn changed(self, reading_copy: ListedReadingCopy) {
        _ = self.chosen.try_set(Some(reading_copy));
        self.copies.refetch();
    }
}

/// The copy's menu, for every reader: marking it read, or not read again; and, for whoever made it or an owner,
/// renaming it, extending its times or deleting it.
pub fn copy_tools(progress: Progress, changing: Option<Changing>) -> impl IntoView {
    CopyTools::of(progress, changing).view()
}

/// The copy's menu, as `copy_tools` tells: whether it is open, and which of its dialogs is asked for.
#[derive(Clone, Copy)]
struct CopyTools {
    progress: Progress,
    changing: Option<Changing>,
    open: RwSignal<bool>,
    asking: RwSignal<Option<Asking>>,
    button: NodeRef<html::Button>,
    may_change: Memo<bool>,
}

impl CopyTools {
    fn of(progress: Progress, changing: Option<Changing>) -> Self {
        let chosen = changing.map(|changing| changing.chosen);

        Self {
            progress,
            changing,
            open: RwSignal::new(false),
            asking: RwSignal::new(None),
            button: NodeRef::new(),
            may_change: Memo::new(move |_| {
                chosen.is_some_and(|chosen| {
                    chosen.with(|held| held.as_ref().is_some_and(|copy| copy.may_change))
                })
            }),
        }
    }

    /// Closes the menu, and gives the focus back to its button.
    fn close(self) {
        self.open.set(false);
        if let Some(button) = self.button.get_untracked() {
            _ = button.focus();
        }
    }

    /// Closes the menu, and opens one of its dialogs.
    fn ask(self, what: Asking) {
        self.open.set(false);
        self.asking.set(Some(what));
    }

    /// Marks the copy read, or not read again where it was read to the end.
    fn turn_read(self) {
        self.open.set(false);
        self.progress.turn_read();
    }

    fn view(self) -> impl IntoView {
        let holder: NodeRef<html::Div> = NodeRef::new();
        switcher::closed_when_clicked_away(holder, self.open);

        html::div().class("copy-tools").node_ref(holder).child((
            html::button()
                .node_ref(self.button)
                .r#type("button")
                .class("tools-button")
                .attr("aria-label", speech::said("copy-tools"))
                .attr("title", speech::said("copy-tools"))
                .attr("aria-haspopup", "menu")
                .attr("aria-controls", MENU)
                .attr("aria-expanded", move || self.open.get().to_string())
                .on(ev::click, move |_| {
                    self.open.update(|shown| *shown = !*shown)
                })
                .child(icons::mark(Icon::More)),
            move || self.open.get().then(|| self.menu()),
            move || self.dialog(),
        ))
    }

    fn menu(self) -> impl IntoView {
        html::div()
            .id(MENU)
            .class("tools-menu")
            .role("menu")
            .on(ev::keydown, move |pressed| {
                if pressed.key() == "Escape" {
                    self.close();
                }
            })
            .child((
                html::button()
                    .r#type("button")
                    .role("menuitem")
                    .on(ev::click, move |_| self.turn_read())
                    .child(move || {
                        speech::say(if self.progress.read_to_the_end() {
                            "copy-mark-not-read"
                        } else {
                            "copy-mark-read"
                        })
                    }),
                move || self.may_change.get().then(|| self.changes()),
            ))
    }

    /// What whoever made the copy or an owner may change of it.
    fn changes(self) -> impl IntoView {
        (
            html::hr(),
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::click, move |_| self.ask(Asking::Rename))
                .child(speech::said("copy-rename")),
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::click, move |_| self.ask(Asking::Extend))
                .child(speech::said("copy-extend")),
            html::button()
                .r#type("button")
                .role("menuitem")
                .class("danger")
                .on(ev::click, move |_| self.ask(Asking::Delete))
                .child(speech::said("copy-delete")),
        )
    }

    /// The dialog asked for, if any.
    fn dialog(self) -> Option<AnyView> {
        let asked = self.asking.get()?;
        let changing = self.changing?;
        let asking = self.asking;

        Some(match asked {
            Asking::Rename => untrack(|| CopyRenaming::of(changing, asking))
                .view()
                .into_any(),
            Asking::Extend => untrack(|| CopyExtension::of(changing, asking))
                .view()
                .into_any(),
            Asking::Delete => untrack(|| CopyDeletion::of(changing, asking))
                .view()
                .into_any(),
        })
    }
}
