use leptos::html;
use leptos::html::Input;
use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::A;
use leptos_router::hooks;

use crate::ideas::followed::FollowedIdeas;
use crate::ideas::model::{Idea, IdeaId};
use crate::ideas::service;
use crate::members::roles::Roles;
use crate::shared::browser::route;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// The ideas of a project, each leading to its own page, followed live;
/// an author captures a new one by its title above them.
#[derive(Clone, Copy)]
pub struct IdeaPool {
    project: StoredValue<String>,
    may_write: Memo<bool>,
    refused: Refused,
    title: NodeRef<Input>,
    followed: FollowedIdeas,
    capturing: Act<()>,
}

impl IdeaPool {
    pub fn of_project(project: String) -> Self {
        let id = route::project_id(&project);
        let roles = expect_context::<Roles>();
        let project = StoredValue::new(project);
        let refused = Refused::new();
        let title: NodeRef<Input> = NodeRef::new();
        let failed = move |failure| refused.tell(failure);
        let followed = match just_deleted() {
            Some(idea) => FollowedIdeas::follow_without(&id, &idea, failed),
            None => FollowedIdeas::follow(&id, failed),
        };

        Self {
            project,
            may_write: Memo::new(move |_| project.with_value(|project| roles.may_write(project))),
            refused,
            title,
            followed,
            capturing: Act::new(move |(), _: Here| {
                let project = id.clone();
                let field = title.get().expect("the title field should be mounted");
                let saying = field.value();
                field.set_value("");

                async move {
                    match service::capture(&project, &saying).await {
                        Ok(idea) => {
                            refused.clear();
                            followed.copies().take_in(idea.id.clone(), idea);
                        }
                        Err(failure) => refused.tell(failure),
                    }
                }
            }),
        }
    }

    fn ideas(self) -> Vec<Idea> {
        self.followed.copies().shown()
    }

    fn nothing_yet(self) -> &'static str {
        if self.followed.is_read() {
            "ideas-empty"
        } else {
            "loading"
        }
    }

    pub fn view(self) -> impl IntoView {
        html::section().class("pool").child((
            move || self.may_write.get().then(|| self.capture()),
            self.refused.shown(),
            move || {
                (self.ideas().is_empty()).then(|| {
                    html::p()
                        .class("empty")
                        .child(speech::said(self.nothing_yet()))
                })
            },
            html::ul()
                .class("ideas")
                .attr("aria-label", speech::said("ideas"))
                .child(move || {
                    self.ideas()
                        .into_iter()
                        .map(|idea| self.row(idea))
                        .collect_view()
                }),
        ))
    }

    /// The field an author captures a new idea in, by its title.
    fn capture(self) -> impl IntoView {
        html::form()
            .class("capture")
            .on(ev::submit, move |event| {
                event.prevent_default();
                self.capturing.start(());
            })
            .child((
                html::input()
                    .r#type("text")
                    .attr("aria-label", speech::said("idea-asked"))
                    .placeholder(speech::said("idea-asked"))
                    .node_ref(self.title),
                html::button()
                    .r#type("submit")
                    .attr("aria-busy", move || self.capturing.busy())
                    .child(speech::said("ideas-capture")),
            ))
    }

    fn row(self, idea: Idea) -> impl IntoView {
        let href = self
            .project
            .with_value(|project| route::idea(project, &idea.id, &idea.title));
        let shown = idea.shown_as().to_owned();

        html::li().child((view! {
            <A href=href attr:class="name">
                {shown}
            </A>
        },))
    }
}

/// The idea that was deleted on the page this one was reached from, if any.
fn just_deleted() -> Option<IdeaId> {
    hooks::use_location()
        .state
        .get_untracked()
        .to_js_value()
        .as_string()
        .map(IdeaId::from)
}
