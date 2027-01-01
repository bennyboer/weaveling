use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::NavigateOptions;
use leptos_router::components::A;
use leptos_router::hooks;

use crate::outline::model::SectionId;
use crate::shared::browser::route;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::side::Side;
use crate::writing::structure::Structure;
use crate::writing::walk::Stop;

/// The name of the section shown in a view's address, as in `…/write?section=…`.
const IN_THE_ADDRESS: &str = "section";

/// A view whose path ends in the section it shows: the writing view, or the comments view.
/// Both keep one pick per project in this browser, so a section picked in one is shown in the other too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShownIn {
    Writing,
    Comments,
}

impl ShownIn {
    fn at(self, project: &str) -> String {
        match self {
            Self::Writing => route::writing(project),
            Self::Comments => route::comments(project),
        }
    }
}

/// A section the writing view can show alone, with its title and how deep it is nested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub section: SectionId,
    pub title: String,
    pub depth: usize,
}

/// The sections the open writing view can be narrowed to, in reading order.
/// The writing view tells them as its outline changes, and the path's step lists them.
#[derive(Clone, Copy)]
pub struct SectionsToShow {
    choices: RwSignal<Vec<Choice>>,
}

impl SectionsToShow {
    pub fn none() -> Self {
        Self {
            choices: RwSignal::new(Vec::new()),
        }
    }

    pub fn tell(self, choices: Vec<Choice>) {
        if self.choices.with_untracked(|told| *told != choices) {
            self.choices.set(choices);
        }
    }

    pub fn forget(self) {
        self.tell(Vec::new());
    }

    fn title_of(self, section: &SectionId) -> Option<String> {
        self.choices.with(|choices| {
            choices
                .iter()
                .find(|choice| choice.section == *section)
                .map(|choice| choice.title.clone())
        })
    }
}

/// The section the address asks the writing view to show, or none for the whole work.
pub fn picked() -> Memo<Option<SectionId>> {
    let query = hooks::use_query_map();

    Memo::new(move |_| query.read().get(IN_THE_ADDRESS).map(SectionId::from))
}

/// The section the writing view shows alone: the one picked in the address, while the work holds it.
/// The loose side shows no section. The whole work is shown again, and the pick let go,
/// when the work turns out not to hold the section picked, and before the view lands outside it.
#[derive(Clone, Copy)]
pub struct SectionShown {
    structure: Structure,
    section: Memo<Option<SectionId>>,
    whole_work: StoredValue<Box<dyn Fn()>, LocalStorage>,
}

impl SectionShown {
    pub fn of(structure: Structure, side: Side) -> Self {
        let picked = crate::writing::section_shown::picked();
        let shown = Self {
            structure,
            section: Memo::new(move |_| match side {
                Side::Loose => None,
                Side::Work => picked
                    .get()
                    .filter(|section| !structure.sections_within(section).is_empty()),
            }),
            whole_work: StoredValue::new_local(Box::new(
                crate::writing::section_shown::showing_the_whole_work(),
            )),
        };
        if side == Side::Work {
            shown.let_go_of_a_pick_not_in_the_work(picked);
        }

        shown
    }

    /// The section shown, or none while the whole work is shown.
    pub fn section(self) -> Option<SectionId> {
        self.section.get()
    }

    /// Shows the whole work before the view lands on a stop outside the section shown.
    pub fn make_room_for(self, stop: &Stop) {
        let Some(shown) = self.section.get_untracked() else {
            return;
        };
        let outside = untrack(|| {
            let landed_in = match stop {
                Stop::Heading(section) | Stop::Opening(section) => Some(section.clone()),
                Stop::Scene(scene) => self.structure.section_holding(scene),
            };

            landed_in
                .is_some_and(|section| !self.structure.sections_within(&shown).contains(&section))
        });

        if outside {
            self.whole_work.with_value(|show| show());
        }
    }

    fn let_go_of_a_pick_not_in_the_work(self, picked: Memo<Option<SectionId>>) {
        Effect::new(move |_| {
            let gone = picked.get().is_some() && self.section.get().is_none();

            if gone && self.structure.is_open() {
                self.whole_work.with_value(|show| show());
            }
        });
    }
}

/// Shows the whole work in place of the section picked: the pick leaves the address,
/// which keeps the rest of what it asks for, and this browser forgets it.
pub fn showing_the_whole_work() -> impl Fn() {
    let params = hooks::use_params_map();
    let navigate = hooks::use_navigate();

    move || {
        let Some(project) = params.read_untracked().get("project") else {
            return;
        };
        crate::writing::section_shown::remember(&project, None);
        let Some(here) = route::here_without(&[IN_THE_ADDRESS]) else {
            return;
        };
        navigate(
            &here,
            NavigateOptions {
                replace: true,
                ..Default::default()
            },
        );
    }
}

/// Where a view of a project shows the given section, or the whole work.
pub fn address(shown_in: ShownIn, project: &str, section: Option<&SectionId>) -> String {
    match section {
        Some(section) => format!("{}?{IN_THE_ADDRESS}={section}", shown_in.at(project)),
        None => shown_in.at(project),
    }
}

/// The section last picked in this browser for a project, if any.
fn remembered(project: &str) -> Option<SectionId> {
    crate::shared::browser::kept::recall(&crate::writing::section_shown::kept_as(project))
        .map(SectionId::from)
}

/// Opening a view without a section in its address goes back to the one last picked in this browser.
pub fn back_to_the_last_pick(shown_in: ShownIn) {
    let params = hooks::use_params_map();
    let query = hooks::use_query_map();
    let navigate = hooks::use_navigate();

    Effect::new(move |_| {
        let Some(project) = params.read_untracked().get("project") else {
            return;
        };
        if query.read_untracked().get(IN_THE_ADDRESS).is_some() {
            return;
        }
        if let Some(section) = crate::writing::section_shown::remembered(&project) {
            let mut asked = query.read_untracked().clone();
            asked.insert(IN_THE_ADDRESS, section.to_string());
            navigate(
                &format!("{}{}", shown_in.at(&project), asked.to_query_string()),
                NavigateOptions {
                    replace: true,
                    ..Default::default()
                },
            );
        }
    });
}

/// Keeps the section picked for a project in this browser, or forgets it for the whole work.
fn remember(project: &str, section: Option<&SectionId>) {
    let key = crate::writing::section_shown::kept_as(project);
    match section {
        Some(section) => crate::shared::browser::kept::keep(&key, section.as_str()),
        None => crate::shared::browser::kept::forget(&key),
    }
}

/// The key a project's pick is kept under. It names the project by its id, which a rename leaves alone.
fn kept_as(project: &str) -> String {
    format!("weaveling.section-shown.{}", route::project_id(project))
}

/// The path's step after a view: a button naming the section shown,
/// opening a list of the whole work and every section to show instead.
pub fn switch(project: String, shown_in: ShownIn) -> impl IntoView {
    let choices = expect_context::<SectionsToShow>();
    let picked = crate::writing::section_shown::picked();
    let disclosure = Disclosure::new();
    let project = StoredValue::new(project);

    let named = move || {
        picked
            .get()
            .and_then(|section| choices.title_of(&section))
            .unwrap_or_else(|| speech::say("section-shown-whole-work"))
    };

    disclosure.holder().class("section-switch").child((
        disclosure
            .button()
            .class("section-button")
            .attr("aria-current", "page")
            .attr("title", speech::said("section-shown"))
            .child((html::span().child(named), icons::mark(Icon::Open))),
        disclosure.shown(move || {
            html::nav()
                .class("section-list")
                .attr("aria-label", speech::said("section-shown"))
                .on(ev::click, move |_| disclosure.close())
                .child((
                    crate::writing::section_shown::choice(project, shown_in, None, picked),
                    move || {
                        choices
                            .choices
                            .get()
                            .into_iter()
                            .map(|choice| {
                                crate::writing::section_shown::choice(
                                    project,
                                    shown_in,
                                    Some(choice),
                                    picked,
                                )
                            })
                            .collect_view()
                    },
                ))
        }),
    ))
}

/// One entry of the list: a section, indented as deep as it is nested, or the whole work.
fn choice(
    project: StoredValue<String>,
    shown_in: ShownIn,
    choice: Option<Choice>,
    picked: Memo<Option<SectionId>>,
) -> impl IntoView {
    let section = choice.as_ref().map(|choice| choice.section.clone());
    let here = picked.get_untracked() == section;
    let depth = choice.as_ref().map_or(0, |choice| choice.depth);
    let named = choice.map_or_else(
        || speech::say("section-shown-whole-work"),
        |choice| choice.title,
    );
    let href = project.with_value(|project| address(shown_in, project, section.as_ref()));

    view! {
        <A
            href=href
            exact=true
            attr:class=if here { "here" } else { "" }
            attr:style=format!("--depth: {depth}")
            on:click=move |_| project.with_value(|project| remember(project, section.as_ref()))
        >
            <span>{named}</span>
        </A>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_names_the_section_shown_or_none_for_the_whole_work() {
        // given: a section of a project
        let section = SectionId::from("section_7".to_owned());

        // expect: the section in the address of the writing view
        assert_eq!(
            address(ShownIn::Writing, "loom-project_1", Some(&section)),
            "/projects/loom-project_1/write?section=section_7"
        );
        // and: in the comments view's
        assert_eq!(
            address(ShownIn::Comments, "loom-project_1", Some(&section)),
            "/projects/loom-project_1/comments?section=section_7"
        );
        // and: no section for the whole work
        assert_eq!(
            address(ShownIn::Writing, "loom-project_1", None),
            "/projects/loom-project_1/write"
        );
    }

    #[test]
    fn a_pick_is_kept_under_the_project_id_so_a_rename_keeps_it() {
        // expect: the same key before and after the project is renamed
        assert_eq!(
            kept_as("the-loom-project_1"),
            kept_as("the-new-loom-project_1")
        );
        // and: another project has its own
        assert_ne!(kept_as("the-loom-project_1"), kept_as("the-loom-project_2"));
    }
}
