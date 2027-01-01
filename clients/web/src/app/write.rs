use leptos::IntoView;
use leptos::prelude::*;
use leptos::view;
use leptos_router::NavigateOptions;
use leptos_router::components::Redirect;
use leptos_router::hooks;

use crate::app::project_page;
use crate::members::roles::Roles;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::shell::Viewing;
use crate::writing::section_shown::ShownIn;
use crate::writing::side::Side;

#[component]
pub fn ProjectPage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        params
            .read()
            .get("project")
            .map(|project| view! { <Redirect path=route::writing(&project) options=replacing() /> })
    }
}

fn replacing() -> NavigateOptions {
    NavigateOptions {
        replace: true,
        ..Default::default()
    }
}

#[component]
pub fn WritePage() -> impl IntoView {
    writing_on(Side::Work)
}

#[component]
pub fn LooseScenesPage() -> impl IntoView {
    writing_on(Side::Loose)
}

fn writing_on(side: Side) -> impl IntoView {
    let following =
        StoredValue::new(untrack(|| hooks::use_query_map().read().get("scene")).map(SceneId::from));
    let asset = StoredValue::new(untrack(|| hooks::use_query_map().read().get("asset")));

    if side == Side::Work {
        crate::writing::section_shown::back_to_the_last_pick(ShownIn::Writing);
    }
    let roles = expect_context::<Roles>();

    project_page::project_page(Viewing::Write, move |project| {
        let project = StoredValue::new(project);
        let may_write = Memo::new(move |_| project.with_value(|project| roles.may_write(project)));

        move || match may_write.get() {
            true => untrack(|| {
                crate::writing::write_view::of_project(
                    project.get_value(),
                    following.get_value(),
                    asset.get_value(),
                    side,
                )
            })
            .into_any(),
            false => {
                let board = project.with_value(|project| route::board(project));

                view! { <Redirect path=board options=replacing() /> }.into_any()
            }
        }
    })
}
