use fluent_bundle::FluentArgs;
use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev};

use crate::dialog;
use crate::icons;
use crate::icons::Icon;
use crate::ideas::model::{Idea, IdeaId};
use crate::speech;
#[derive(Clone, Copy)]
pub struct Wording {
    pub title: &'static str,
    pub listed: &'static str,
    pub every_one_taken: &'static str,
    pub confirmed: &'static str,
}

pub const LINKING: Wording = Wording {
    title: "link-ideas",
    listed: "ideas-to-link",
    every_one_taken: "every-idea-linked",
    confirmed: "link-ideas-confirm",
};

pub fn link_dialog(
    wording: Wording,
    waiting: Signal<Vec<Idea>>,
    link: impl Fn(Vec<IdeaId>) + Copy + Send + Sync + 'static,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    IdeaLinking::among(wording, waiting).view(link, close)
}

/// The ideas waiting to be linked, found by what is typed, and those ticked to be linked together.
/// Built once, its search field takes the focus.
#[derive(Clone, Copy)]
struct IdeaLinking {
    wording: Wording,
    waiting: Signal<Vec<Idea>>,
    finding: RwSignal<String>,
    chosen: RwSignal<Vec<IdeaId>>,
    search: NodeRef<html::Input>,
}

impl IdeaLinking {
    fn among(wording: Wording, waiting: Signal<Vec<Idea>>) -> Self {
        let linking = Self {
            wording,
            waiting,
            finding: RwSignal::new(String::new()),
            chosen: RwSignal::new(Vec::new()),
            search: NodeRef::new(),
        };
        Effect::new(move || {
            if let Some(field) = linking.search.get() {
                let _ = field.focus();
            }
        });

        linking
    }

    fn matching(self) -> Vec<Idea> {
        crate::scenes::link_dialog::matching(self.waiting.get(), &self.finding.get())
    }

    fn ticked(self, idea: &IdeaId) -> bool {
        self.chosen.with(|held| held.contains(idea))
    }

    fn tick(self, idea: &IdeaId) {
        self.chosen
            .update(|held| crate::scenes::link_dialog::turned(held, idea));
    }

    fn view(
        self,
        link: impl Fn(Vec<IdeaId>) + Copy + Send + Sync + 'static,
        close: impl Fn() + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        dialog::modal(
            Signal::derive(speech::said(self.wording.title)),
            "",
            close,
            (
                html::input()
                    .r#type("search")
                    .attr("aria-label", speech::said("find-an-idea"))
                    .attr("placeholder", speech::said("find-an-idea"))
                    .node_ref(self.search)
                    .on(ev::input, move |event| {
                        self.finding.set(event_target_value(&event));
                    }),
                move || self.choices(),
                self.actions(link, close),
            ),
        )
    }

    /// The ideas that match what is typed, each to be ticked, or why there are none.
    fn choices(self) -> AnyView {
        let found = self.matching();

        if found.is_empty() {
            let why = match self.waiting.with(Vec::is_empty) {
                true => self.wording.every_one_taken,
                false => "no-idea-matches",
            };

            return html::p().class("empty").child(speech::said(why)).into_any();
        }

        html::ul()
            .class("choices")
            .attr("aria-label", speech::said(self.wording.listed))
            .child(
                found
                    .into_iter()
                    .map(|idea| self.choice(idea))
                    .collect::<Vec<_>>(),
            )
            .into_any()
    }

    fn choice(self, idea: Idea) -> impl IntoView {
        let shown = idea.shown_as().to_owned();
        let id = StoredValue::new(idea.id);

        html::li().child(
            html::label().child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || id.with_value(|id| self.ticked(id)))
                    .on(ev::change, move |_| id.with_value(|id| self.tick(id))),
                icons::mark(Icon::Idea),
                shown,
            )),
        )
    }

    fn actions(
        self,
        link: impl Fn(Vec<IdeaId>) + Copy + Send + Sync + 'static,
        close: impl Fn() + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        let (chosen, confirmed) = (self.chosen, self.wording.confirmed);

        html::div().class("dialog-actions").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| close())
                .child(speech::said("cancel")),
            html::button()
                .r#type("button")
                .disabled(move || chosen.with(Vec::is_empty))
                .on(ev::click, move |_| {
                    link(chosen.get_untracked());
                    close();
                })
                .child(move || {
                    let mut args = FluentArgs::new();
                    args.set("count", chosen.with(Vec::len));

                    speech::say_with_args(confirmed, &args)
                }),
        ))
    }
}

/// The ideas whose title holds what is typed, ignoring case and the spaces around it.
fn matching(waiting: Vec<Idea>, typed: &str) -> Vec<Idea> {
    let wanted = typed.to_lowercase();

    waiting
        .into_iter()
        .filter(|idea| idea.shown_as().to_lowercase().contains(wanted.trim()))
        .collect()
}

/// Ticks an idea not ticked yet, or unticks one that is.
fn turned(held: &mut Vec<IdeaId>, idea: &IdeaId) {
    match held.iter().position(|it| it == idea) {
        Some(at) => {
            held.remove(at);
        }
        None => held.push(idea.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::model::ProjectId;

    fn an_idea(id: &str, title: &str) -> Idea {
        Idea {
            id: IdeaId::from(id.to_owned()),
            version: 1,
            project: ProjectId::from("project_1".to_owned()),
            title: title.to_owned(),
        }
    }

    #[test]
    fn the_ideas_found_hold_what_is_typed_in_any_case() {
        // given:
        let waiting = vec![
            an_idea("idea_1", "The Storm"),
            an_idea("idea_2", "Calm Sea"),
        ];

        // when:
        let found = crate::scenes::link_dialog::matching(waiting, " storm ");

        // then:
        assert_eq!(found, vec![an_idea("idea_1", "The Storm")]);
    }

    #[test]
    fn an_idea_ticked_twice_is_ticked_no_more() {
        // given:
        let idea = IdeaId::from("idea_1".to_owned());
        let mut held = Vec::new();

        // when:
        crate::scenes::link_dialog::turned(&mut held, &idea);

        // then:
        assert_eq!(held, vec![idea.clone()]);

        // when:
        crate::scenes::link_dialog::turned(&mut held, &idea);

        // then:
        assert!(held.is_empty());
    }
}
