use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};
use web_sys::HtmlInputElement;

use crate::outline::dragging;
use crate::outline::dragging::Landing;
use crate::outline::intent::Urge;
use crate::outline::model::{Section, SectionId};
use crate::outline::tree::OutlineTree;
use crate::shared::components::dialog;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::Speech;

#[derive(Clone)]
pub(super) struct RenamedMeanwhile {
    pub(super) section: SectionId,
    pub(super) mine: String,
    pub(super) theirs: String,
    pub(super) field: NodeRef<html::Input>,
}

/// A section's row in the tree: its grip, its fold, its title to edit, and what may be done to it.
/// Built once for a section, it takes the focus when the section was just added or is edited.
#[derive(Clone, Copy)]
pub(super) struct Row {
    section: StoredValue<SectionId>,
    tree: OutlineTree,
    field: NodeRef<html::Input>,
    /// The title as it was when the field took the focus.
    began_with: StoredValue<Option<String>>,
}

impl Row {
    pub(super) fn of(section: Section, tree: OutlineTree) -> Self {
        let row = Self {
            section: StoredValue::new(section.section),
            tree,
            field: NodeRef::new(),
            began_with: StoredValue::new(None),
        };
        row.take_the_focus_when_wanted();

        row
    }

    fn take_the_focus_when_wanted(self) {
        let outline = self.tree.outline();

        Effect::new(move |_| {
            let wanted = outline.just_added().or_else(|| self.tree.editing());

            if self
                .section
                .with_value(|section| wanted.as_ref() == Some(section))
                && let Some(field) = self.field.get()
            {
                let elsewhere = document().active_element().is_none_or(|already| {
                    !already.is_same_node(Some(AsRef::<web_sys::Node>::as_ref(&field)))
                });

                if elsewhere {
                    let _ = field.focus();

                    if outline.just_added().is_some() {
                        field.select();
                        outline.settled_in();
                    }
                }
            }
        });
    }

    fn id(self) -> SectionId {
        self.section.get_value()
    }

    fn title(self) -> String {
        self.section
            .with_value(|section| self.tree.outline().title_of(section))
    }

    /// The title the section is named by, or "untitled" while it has none.
    fn named_as(self) -> String {
        crate::outline::tree::shown_or_blank(&self.title())
    }

    fn bears(self) -> bool {
        self.section.with_value(|section| self.tree.bears(section))
    }

    fn folded(self) -> bool {
        self.section.with_value(|section| self.tree.folded(section))
    }

    fn lands(self, landing: fn(SectionId) -> Landing) -> bool {
        self.tree.lands(&landing(self.id()))
    }

    pub(super) fn view(self) -> impl IntoView {
        let tree = self.tree;

        html::div()
            .class("row")
            .class(("landing", move || {
                self.section
                    .with_value(|section| tree.is_carried_over(section))
            }))
            .class(("nesting", move || self.lands(Landing::Into)))
            .class(("above", move || self.lands(Landing::Before)))
            .class(("below", move || self.lands(Landing::After)))
            .class(("hauled", move || {
                self.section.with_value(|section| tree.is_hauled(section))
            }))
            .attr("data-section", self.section.with_value(ToString::to_string))
            .on(ev::click, move |_| tree.put_carried_into(self.id()))
            .child((
                tree.may_write_untracked()
                    .then(|| dragging::grip(self.section, tree)),
                move || self.fold(),
                self.title_field(),
                move || self.hollow(),
                tree.may_write_untracked().then(|| self.actions()),
            ))
    }

    /// What folds or opens the section, where it holds anything; else a stub in its place.
    fn fold(self) -> AnyView {
        if !self.bears() {
            return html::span().class("stub").into_any();
        }

        html::button()
            .r#type("button")
            .class("fold")
            .attr("aria-label", move || {
                speech::say_with("outline-fold", &[("section", self.named_as().into())])
            })
            .attr("aria-expanded", move || (!self.folded()).to_string())
            .on(ev::click, move |event| {
                event.stop_propagation();
                self.section
                    .with_value(|section| self.tree.turn_fold(section));
            })
            .child(move || match self.folded() {
                true => icons::mark(Icon::Closed),
                false => icons::mark(Icon::Open),
            })
            .into_any()
    }

    fn title_field(self) -> impl IntoView {
        let tree = self.tree;
        let own = Memo::new(move |_| self.title());

        html::input()
            .r#type("text")
            .class("title")
            .attr("aria-label", move || {
                speech::say_with("outline-section", &[("section", self.named_as().into())])
            })
            .placeholder(speech::said("untitled"))
            .prop("readOnly", move || !tree.may_write())
            .prop("value", move || self.shown_title(own.get()))
            .node_ref(self.field)
            .on(ev::focusin, move |_| {
                self.began_with.set_value(Some(self.title()));
                tree.begin_editing(self.id());
            })
            .on(ev::keydown, move |event| self.pressed(&event))
            .on(ev::focusout, move |event| self.settle(&event))
    }

    /// The title the field shows: what is being typed while it has the focus, else the title held.
    fn shown_title(self, title: String) -> String {
        match self
            .field
            .get_untracked()
            .filter(|shown| shown.matches(":focus").unwrap_or(false))
        {
            Some(typing) => typing.value(),
            None => title,
        }
    }

    fn pressed(self, event: &ev::KeyboardEvent) {
        let (tree, outline) = (self.tree, self.tree.outline());

        match event.key().as_str() {
            "Enter" if tree.may_write_untracked() => {
                event.prevent_default();
                self.settle(event);
                outline.add_after(&self.id());
            }
            "Tab" if tree.may_write_untracked() => {
                event.prevent_default();
                self.settle(event);
                outline.urge(
                    self.id(),
                    match event.shift_key() {
                        true => Urge::Promote,
                        false => Urge::Demote,
                    },
                );
            }
            "ArrowUp" if event.alt_key() && tree.may_write_untracked() => {
                event.prevent_default();
                outline.urge(self.id(), Urge::Earlier);
            }
            "ArrowDown" if event.alt_key() && tree.may_write_untracked() => {
                event.prevent_default();
                outline.urge(self.id(), Urge::Later);
            }
            "Escape" => {
                tree.stop_editing();

                let _ = event_target::<HtmlInputElement>(event).blur();
            }
            _ => {}
        }
    }

    /// Takes in the title written, unless it is unchanged,
    /// or asks which title to keep where someone else renamed the section meanwhile.
    fn settle(self, event: &ev::Event) {
        let outline = self.tree.outline();
        let section = self.id();
        let written = event_target_value(event);
        let now = outline.title_of(&section);
        let began = self.began_with.get_value();

        if began.as_deref() == Some(written.as_str()) {
            if now != written {
                event_target::<HtmlInputElement>(event).set_value(&now);
            }
            return;
        }
        if now == written {
            return;
        }
        if began.is_some_and(|began| began != now) {
            let asked = RenamedMeanwhile {
                section,
                mine: written,
                theirs: now,
                field: self.field,
            };
            let tree = self.tree;
            _ = set_timeout(move || tree.ask_which_title(asked), Duration::ZERO);
            return;
        }
        outline.retitle(section, written);
    }

    fn hollow(self) -> Option<impl IntoView + use<>> {
        (!self.bears()).then(|| {
            html::span()
                .class("hollow")
                .child((icons::mark(Icon::Hollow), "empty"))
        })
    }

    fn actions(self) -> impl IntoView {
        html::div()
            .class("row-actions")
            .attr("role", "toolbar")
            .attr("aria-label", move || {
                speech::say_with("outline-actions", &[("section", self.named_as().into())])
            })
            .child((
                self.urging(Urge::Earlier),
                self.urging(Urge::Later),
                self.urging(Urge::Promote),
                self.urging(Urge::Demote),
                self.writing(),
                self.pruning(),
            ))
    }

    fn urging(self, urge: Urge) -> impl IntoView {
        let outline = self.tree.outline();
        let (named, icon) = match urge {
            Urge::Earlier => ("outline-move-earlier", Icon::Earlier),
            Urge::Later => ("outline-move-later", Icon::Later),
            Urge::Promote => ("outline-promote", Icon::Promote),
            Urge::Demote => ("outline-demote", Icon::Demote),
        };

        html::button()
            .r#type("button")
            .attr("aria-label", move || {
                speech::say_with(named, &[("section", self.named_as().into())])
            })
            .prop("disabled", move || {
                !self
                    .section
                    .with_value(|section| outline.can(section, urge))
            })
            .on(ev::click, move |event| {
                event.stop_propagation();
                outline.urge(self.id(), urge);
            })
            .child(icons::mark(icon))
    }

    fn writing(self) -> impl IntoView {
        let outline = self.tree.outline();

        html::button()
            .r#type("button")
            .attr("aria-busy", move || {
                self.section
                    .with_value(|section| outline.writing_in(section))
            })
            .attr("aria-label", move || {
                speech::say_with("outline-write-in", &[("section", self.named_as().into())])
            })
            .attr("title", move || {
                speech::say_with("outline-write-in", &[("section", self.named_as().into())])
            })
            .on(ev::click, move |event| {
                event.stop_propagation();
                outline.write_in(self.id());
            })
            .child(icons::mark(Icon::Quill))
    }

    fn pruning(self) -> impl IntoView {
        let outline = self.tree.outline();

        html::button()
            .r#type("button")
            .attr("aria-label", move || {
                speech::say_with("outline-remove", &[("section", self.named_as().into())])
            })
            .on(ev::click, move |event| {
                event.stop_propagation();
                outline.remove(self.id());
            })
            .child(icons::mark(Icon::Remove))
    }
}

/// The dialog that asks which title to keep, where someone else renamed a section while it was edited.
pub(super) fn renamed_meanwhile(asked: RenamedMeanwhile, tree: OutlineTree) -> impl IntoView {
    let close = move || tree.stop_asking_which_title();
    let speech = expect_context::<Speech>();
    let asked = StoredValue::new(asked);
    let told = move || {
        asked.with_value(|asked| {
            speech.say_with(
                "renamed-meanwhile-told",
                &[
                    ("theirs", asked.theirs.as_str().into()),
                    ("mine", asked.mine.as_str().into()),
                ],
            )
        })
    };

    dialog::modal(
        Signal::derive(speech::said("renamed-meanwhile")),
        "",
        close,
        (
            html::p().child(told),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| {
                        asked.with_value(|asked| {
                            if let Some(shown) = asked.field.get_untracked() {
                                shown.set_value(&asked.theirs);
                            }
                        });
                        close();
                    })
                    .child(speech::said("renamed-meanwhile-theirs")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .on(ev::click, move |_| {
                        asked.with_value(|asked| {
                            tree.outline()
                                .retitle(asked.section.clone(), asked.mine.clone())
                        });
                        close();
                    })
                    .child(speech::said("renamed-meanwhile-mine")),
            )),
        ),
    )
}
