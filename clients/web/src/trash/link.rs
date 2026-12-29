use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, html, view};
use leptos_router::components::A;

use crate::members::roles::Roles;
use crate::projects::model::ProjectId;
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::Speech;
use crate::trash::service;

/// How the way to a project's trash is shown: as its icon beside a heading,
/// or with its name too, where it stands among words.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Icon,
    Named,
}

/// The way to a project's trash, with how many things lie in it, for whoever may restore them.
/// It is asked for only once one may, and nothing is shown while the trash is empty.
pub fn link(project: ProjectId, shown: Shown) -> impl IntoView {
    let held = RwSignal::new(0);
    let roles = expect_context::<Roles>();
    let speech = expect_context::<Speech>();
    let segment = StoredValue::new(project.to_string());
    let project = StoredValue::new(project);
    let asked = StoredValue::new(false);
    Effect::new(move || {
        if asked.get_value() || !segment.with_value(|segment| roles.may_write(segment)) {
            return;
        }
        asked.set_value(true);
        let project = project.get_value();
        task::spawn_local(async move {
            if let Ok(found) = service::in_project(&project).await {
                _ = held.try_set(found.len());
            }
        });
    });

    move || {
        let held = held.get();
        let open = held > 0 && segment.with_value(|segment| roles.may_write(segment));
        let told = move || speech.say_with("project-trash-link", &[("count", held.into())]);

        open.then(|| {
            view! {
                <A
                    href=segment.with_value(|segment| route::trash(segment))
                    attr:class="trash-link"
                    attr:aria-label=told
                    attr:title=told
                >
                    {icons::mark(Icon::Trash)}
                    {(shown == Shown::Named)
                        .then(|| {
                            html::span()
                                .class("name")
                                .attr("aria-hidden", "true")
                                .child(speech::said("trash-heading"))
                        })}
                    <span class="count" aria-hidden="true">
                        {held.to_string()}
                    </span>
                </A>
            }
        })
    }
}
