use leptos::IntoView;
use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks;

use crate::app::project_page;
use crate::ideas::idea_inspector::IdeaInspector;
use crate::shared::browser::route;
use crate::shell;
use crate::shell::Inside;
use crate::speech;

#[component]
pub fn IdeaPage() -> impl IntoView {
    let params = hooks::use_params_map();
    let project = Memo::new(move |_| params.read().get("project").unwrap_or_default());
    let asked = Signal::derive(move || {
        params
            .read()
            .get("idea")
            .map(|segment| route::idea_id(&segment))
    });
    let inspector = IdeaInspector::of(project, asked);
    inspector.after_deleting_go_to(route::pool(&project.get_untracked()));
    let ready = Memo::new(move |_| inspector.opened().is_some());

    move || project_page::unless_gone(&project.get(), move || idea_page(inspector, ready))
}

fn idea_page(inspector: IdeaInspector, ready: Memo<bool>) -> impl IntoView {
    (
        move || shell::masthead(Some(Inside::of(&inspector.project(), None))),
        html::main().child(
            html::div()
                .class("column")
                .child((inspector.refused(), move || match ready.get() {
                    true => inspector.view().into_any(),
                    false => html::p()
                        .class("empty")
                        .child(speech::said("idea-opening"))
                        .into_any(),
                })),
        ),
    )
}
