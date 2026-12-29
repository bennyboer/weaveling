use leptos::IntoView;
use leptos::html;
use leptos::prelude::*;

use crate::app::project_page;
use crate::ideas::pool::IdeaPool;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shell::Viewing;
use crate::speech;
use crate::trash::link::Shown;

#[component]
pub fn IdeasPage() -> impl IntoView {
    project_page::project_page(Viewing::Ideas, |project| {
        blocks::page_within(PageFrame {
            style_class: "ideas-page",
            heading: speech::said("ideas"),
            lead: None,
            tabs: html::div()
                .class("list-tabs")
                .child(crate::trash::link::link(
                    route::project_id(&project),
                    Shown::Icon,
                )),
            content: blocks::card("listed", IdeaPool::of_project(project).view()),
        })
    })
}
