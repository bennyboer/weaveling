use leptos::IntoView;
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::components::Redirect;
use leptos_router::hooks;

use crate::app::project_page;
use crate::feedback::model::FeedbackId;
use crate::feedback::page;
use crate::feedback::view;
use crate::shared::browser::route;
use crate::shell::Viewing;

#[component]
pub fn FeedbackPage() -> impl IntoView {
    project_page::project_page(Viewing::Comments, view::feedback_view)
}

/// Where the comments view was called the feedback view: mails sent then still lead here, and on to the comments.
#[component]
pub fn FeedbackMovedPage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        let params = params.read();
        params.get("project").map(|project| {
            let moved_to = match params.get("piece") {
                Some(piece) => route::comment(&project, &FeedbackId::from(piece)),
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

/// A piece of feedback on a page of its own, within the feedback view.
#[component]
pub fn FeedbackPiecePage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        let piece = params.read().get("piece").map(FeedbackId::from);

        piece.map(|piece| {
            project_page::project_page(Viewing::Comments, move |project| {
                page::feedback_piece(project, piece.clone())
            })
        })
    }
}
