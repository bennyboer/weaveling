use leptos::IntoView;
use leptos::html;
use leptos::prelude::*;

use crate::outline::dragging;
use crate::outline::model::Attachment;
use crate::outline::project_outline::ProjectOutline;
use crate::outline::tree::OutlineTree;
use crate::speech;

/// What waits beside the manuscript: the scenes and the ideas not placed yet.
pub(super) fn kept(tree: OutlineTree) -> impl IntoView {
    let outline = tree.outline();

    (
        html::p()
            .class("tally")
            .child(move || crate::outline::waiting::not_in_the_book(outline)),
        crate::outline::waiting::waiting_scenes(tree),
        move || {
            (outline.ready() && outline.waiting_scenes().is_empty()).then(|| {
                html::p()
                    .class("empty")
                    .child(speech::said("outline-every-scene-placed"))
            })
        },
        html::p()
            .class("tally")
            .child(speech::said("outline-ideas")),
        crate::outline::waiting::waiting_ideas(tree),
        html::p()
            .class("how")
            .child(speech::said("outline-how-to-place")),
    )
}

fn waiting_scenes(tree: OutlineTree) -> impl IntoView {
    let outline = tree.outline();

    html::ul()
        .class("waiting")
        .attr("aria-label", speech::said("outline-scenes-waiting"))
        .child(move || {
            outline
                .waiting_scenes()
                .into_iter()
                .map(|scene| {
                    let shown = scene.shown_as();

                    dragging::carried(Attachment::Scene(scene.id), shown, tree)
                })
                .collect::<Vec<_>>()
        })
}

fn waiting_ideas(tree: OutlineTree) -> impl IntoView {
    let outline = tree.outline();

    html::ul()
        .class("waiting")
        .attr("aria-label", speech::said("outline-ideas-waiting"))
        .child(move || {
            outline
                .waiting_ideas()
                .into_iter()
                .map(|idea| {
                    let shown = idea.shown_as().to_owned();

                    dragging::carried(Attachment::Idea(idea.id), shown, tree)
                })
                .collect::<Vec<_>>()
        })
}

/// How many scenes are not in the work yet, as the tray tells it.
pub(super) fn not_in_the_book(outline: ProjectOutline) -> String {
    speech::say_with(
        "outline-not-in-the-book",
        &[("count", outline.waiting_scenes().len().to_string().into())],
    )
}
