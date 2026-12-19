use leptos::html::{self, Li};
use leptos::prelude::*;
use leptos::{IntoView, view};
use leptos_router::components::A;

use crate::outline::in_view::LEAVES_PLACE;
use crate::outline::model::{Attachment, SectionId};
use crate::outline::tree;
use crate::outline::tree::OutlineTree;
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// How many scenes or ideas are drawn together, as one flock, while near the window.
const FLOCK: usize = 50;

/// The scenes or the ideas placed in a section, under a label naming their kind.
pub(super) fn group(
    tree: OutlineTree,
    section: &SectionId,
    kind: &'static str,
    attachments: Vec<Attachment>,
) -> Option<impl IntoView + use<>> {
    (!attachments.is_empty()).then(|| {
        html::li().class("kind").child((
            html::div().class("row").child(
                html::span()
                    .class("kind-label")
                    .child(crate::outline::placed::named_as(kind)),
            ),
            html::ul()
                .class("twigs")
                .attr("aria-label", crate::outline::placed::named_as(kind))
                .child(
                    attachments
                        .chunks(FLOCK)
                        .enumerate()
                        .map(|(nth, flock)| {
                            crate::outline::placed::leaves(
                                tree,
                                format!("{section}/{kind}/{nth}"),
                                flock.to_vec(),
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
        ))
    })
}

/// A flock of scenes or ideas in a section, drawn only while it is near the window.
fn leaves(tree: OutlineTree, place: String, attachments: Vec<Attachment>) -> impl IntoView {
    let spot: NodeRef<Li> = NodeRef::new();
    let rows = attachments.len();
    let near = tree.in_view.watched(place.clone(), spot);

    html::li()
        .class("leaves")
        .class(("waiting", move || !near.get()))
        .attr(LEAVES_PLACE, place)
        .style(("--rows", rows.to_string()))
        .node_ref(spot)
        .child(move || {
            near.get().then(|| {
                html::ul().class("flock").child(
                    attachments
                        .iter()
                        .cloned()
                        .map(|attachment| crate::outline::placed::leaf(tree, attachment))
                        .collect::<Vec<_>>(),
                )
            })
        })
}

fn leaf(tree: OutlineTree, attachment: Attachment) -> impl IntoView {
    let outline = tree.outline();
    let shown = outline.named(&attachment);
    let marked = icons::mark(tree::icon_for(&attachment));
    let at = tree.project.with_value(|project| match &attachment {
        Attachment::Scene(scene) => route::writing_at(project, scene),
        Attachment::Idea(idea) => route::idea(project, idea, &shown),
    });
    let taking_out = tree.may_write_untracked().then(|| {
        let attachment = StoredValue::new(attachment);

        tree::deed(
            speech::say_with("outline-take-out", &[("name", shown.as_str().into())]),
            Icon::Remove,
            move || outline.detach(attachment.get_value()),
        )
    });

    html::li()
        .class("leaf")
        .child(html::div().class("row").child((
            marked,
            view! {
                <A href=at attr:class="name">
                    {shown}
                </A>
            },
            taking_out,
        )))
}

fn named_as(kind: &'static str) -> impl Fn() -> String + Send + Sync + 'static {
    move || match kind {
        "scenes" => speech::say("outline-scenes"),
        _ => speech::say("outline-ideas"),
    }
}
