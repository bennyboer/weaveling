use leptos::IntoView;
use leptos::prelude::*;
use leptos_router::hooks;

use crate::app::project_page;
use crate::feedback::model::FeedbackId;
use crate::feedback::page;
use crate::feedback::view;
use crate::shell::Viewing;

#[component]
pub fn FeedbackPage() -> impl IntoView {
    project_page::project_page(Viewing::Feedback, view::feedback_view)
}

/// A piece of feedback on a page of its own, within the feedback view.
#[component]
pub fn FeedbackPiecePage() -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        let piece = params.read().get("piece").map(FeedbackId::from);

        piece.map(|piece| {
            project_page::project_page(Viewing::Feedback, move |project| {
                page::feedback_piece(project, piece.clone())
            })
        })
    }
}
