use leptos::IntoView;
use leptos::prelude::*;
use leptos_router::hooks;

use crate::app::project_page;
use crate::comments::model::CommentId;
use crate::comments::page;
use crate::comments::view;
use crate::shell::Viewing;
use crate::writing::section_shown::ShownIn;

#[component]
pub fn CommentsPage() -> impl IntoView {
    crate::writing::section_shown::back_to_the_last_pick(ShownIn::Comments);

    project_page::project_page(Viewing::Comments, view::comments_view)
}

/// A comment on a page of its own, within the comments view.
#[component]
pub fn CommentPage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        let comment = params.read().get("comment").map(CommentId::from);

        comment.map(|comment| {
            project_page::project_page(Viewing::Comments, move |project| {
                page::comment(project, comment.clone())
            })
        })
    }
}
