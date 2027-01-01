use std::sync::Arc;

use leptos::html;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, view};
use leptos_router::NavigateOptions;
use leptos_router::components::A;
use leptos_router::hooks;
use leptos_router::location::State;

use crate::ideas::idea_inspector::IdeaInspector;
use crate::ideas::model::Idea;
use crate::ideas::service as idea_service;
use crate::members::roles::Roles;
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::components::toasts::Toasts;
use crate::shared::networking::problem::Refused;
use crate::speech;
use crate::trash::model::TrashedKind;
use crate::trash::told::WentIntoTheTrash;

impl IdeaInspector {
    pub fn view(self) -> impl IntoView {
        (self.name_field(), self.appears_in(), self.deleting())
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

impl IdeaInspector {
    /// The way to delete the idea, for whoever may change it. It goes into the project's trash at once,
    /// and a toast says so, with the way to undo it and the way to the trash.
    fn deleting(self) -> impl IntoView {
        let roles = expect_context::<Roles>();
        let toasts = expect_context::<Toasts>();
        let navigate = StoredValue::new_local(hooks::use_navigate());
        let open_trash = StoredValue::new(crate::trash::told::opening_the_trash(
            &route::project_id(&untrack(|| self.project())),
        ));
        let busy = RwSignal::new(false);
        let delete = move || {
            let Some(idea) = self.opened() else {
                return;
            };
            busy.set(true);
            let (open_trash, refused, gone_to) =
                (open_trash.get_value(), self.refusals(), self.gone_to());
            task::spawn_local(async move {
                let deleted = idea_service::delete(&idea.id, idea.version).await;
                _ = busy.try_set(false);
                if let Err(failure) = deleted {
                    return refused.tell(failure);
                }
                crate::ideas::inspector::tell_trashed(toasts, &idea, open_trash, refused);
                if let Some(to) = gone_to {
                    let left = State::new(Some(idea.id.to_string().into()));
                    _ = navigate.try_with_value(|navigate| {
                        navigate(
                            &to,
                            NavigateOptions {
                                state: left,
                                ..NavigateOptions::default()
                            },
                        )
                    });
                }
            });
        };

        move || {
            roles.may_write(&self.project()).then(|| {
                html::div().class("idea-deleting").child(
                    html::button()
                        .r#type("button")
                        .attr("aria-busy", move || busy.get().to_string())
                        .on(ev::click, move |_| delete())
                        .child((icons::mark(Icon::Trash), speech::said("idea-delete"))),
                )
            })
        }
    }
}

fn tell_trashed(
    toasts: Toasts,
    idea: &Idea,
    open_trash: Arc<dyn Fn() + Send + Sync>,
    refused: Refused,
) {
    let named = idea.title.trim().to_owned();

    crate::trash::told::tell(
        toasts,
        WentIntoTheTrash {
            saying: Arc::new(move || match named.as_str() {
                "" => speech::say("idea-trashed-unnamed"),
                named => speech::say_with("idea-trashed", &[("idea", named.into())]),
            }),
            undo: crate::trash::told::restoring(
                TrashedKind::Idea,
                vec![idea.id.to_string()],
                refused,
            ),
            open_trash: Some(open_trash),
        },
    );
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
