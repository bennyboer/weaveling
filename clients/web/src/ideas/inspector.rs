use leptos::html;
use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::A;

use crate::ideas::idea_inspector::IdeaInspector;
use crate::members::roles::Roles;
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

impl IdeaInspector {
    pub fn view(self) -> impl IntoView {
        (self.name_field(), self.appears_in())
    }

    /// The inspector docked beside the board, once the idea selected is open, with what was refused above it.
    pub fn docked(self) -> impl IntoView {
        let ready = Memo::new(move |_| self.opened().is_some());

        move || {
            ready.get().then(|| {
                html::section()
                    .class("docked-inspector")
                    .attr("aria-label", speech::said("inspector"))
                    .child((self.refused(), self.view()))
            })
        }
    }

    fn name_field(self) -> impl IntoView {
        let roles = expect_context::<Roles>();

        html::h1().class("idea-name").child(
            html::input()
                .r#type("text")
                .prop("readOnly", move || !roles.may_write(&self.project()))
                .attr("aria-label", speech::said("inspector-idea-name"))
                .attr("placeholder", speech::said("untitled"))
                .prop("value", move || {
                    self.opened().map(|idea| idea.title).unwrap_or_default()
                })
                .on(ev::change, move |event| {
                    self.retitle(event_target_value(&event));
                }),
        )
    }

    fn appears_in(self) -> impl IntoView {
        html::section().class("appears-in").child((
            html::h2().child(speech::said("inspector-appears-in")),
            move || self.places(),
        ))
    }

    /// The sections and scenes the idea appears in, each leading there; or that it appears nowhere.
    fn places(self) -> AnyView {
        let sections = self.noting_sections();
        let scenes = self.linking_scenes();

        if sections.is_empty() && scenes.is_empty() {
            return html::p()
                .class("empty")
                .child(speech::said("inspector-appears-nowhere"))
                .into_any();
        }

        let project = self.project();
        let in_sections = sections
            .into_iter()
            .map(|(_, named)| place(Icon::Section, route::outline(&project), named));
        let in_scenes = scenes
            .into_iter()
            .map(|(id, named)| place(Icon::Scene, route::writing_at(&project, &id), named));

        html::ul()
            .attr("aria-label", speech::said("inspector-appears-in"))
            .child(in_sections.chain(in_scenes).collect::<Vec<_>>())
            .into_any()
    }
}

fn place(icon: Icon, at: String, named: String) -> impl IntoView {
    html::li().child((
        icons::mark(icon),
        view! {
            <A href=at attr:class="name">
                {named}
            </A>
        },
    ))
}
