use leptos::IntoView;
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::components::Redirect;
use leptos_router::hooks;

use crate::app::project_page;
use crate::comments::model::CommentId;
use crate::comments::page;
use crate::comments::view;
use crate::shared::browser::route;
use crate::shell::Viewing;
use crate::writing::section_shown::ShownIn;

#[component]
pub fn CommentsPage() -> impl IntoView {
    crate::writing::section_shown::back_to_the_last_pick(ShownIn::Comments);

    project_page::project_page(Viewing::Comments, view::comments_view)
}

/// Where the comments view was called the feedback view: mails sent then still lead here, and on to the comments.
#[component]
pub fn FeedbackAddressMovedPage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        let params = params.read();
        params.get("project").map(|project| {
            let moved_to = match params.get("comment") {
                Some(comment) => route::comment(&project, &CommentId::from(comment)),
                None => route::comments(&project),
            };
            let options = NavigateOptions {
                replace: true,
                ..Default::default()
            };

            view! { <Redirect path=moved_to options /> }
        })
    }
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
