use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::feedback::model::{CommentBlock, CommentRun, Who};
use crate::readings::view::safe_link;
use crate::shared::browser::route;
use crate::speech;

/// Someone mentioned, as a comment shows them: by the name they go by, or as a former member.
pub(crate) fn mentioned(name: Option<&str>) -> String {
    format!(
        "@{}",
        name.map_or_else(|| speech::say("feedback-by-a-former-member"), str::to_owned)
    )
}

/// What a piece of feedback says, or that it was deleted where its words were erased as its writer left.
pub(crate) fn said(blocks: &[CommentBlock], erased: bool) -> impl IntoView + use<> {
    let shown = match erased {
        true => vec![html::p().child(speech::said("feedback-erased")).into_any()],
        false => comment(blocks),
    };

    html::div()
        .class("comment")
        .class(("erased", erased))
        .child(shown)
}

/// What a comment says, drawn as a reading copy's text is: never as markup it brought along.
pub fn comment(blocks: &[CommentBlock]) -> Vec<AnyView> {
    blocks
        .iter()
        .map(|block| match block {
            CommentBlock::Paragraph(runs) => html::p().child(runs_of(runs)).into_any(),
            CommentBlock::List { ordered, items } => {
                let items = items
                    .iter()
                    .map(|item| html::li().child(runs_of(item)))
                    .collect::<Vec<_>>();

                if *ordered {
                    html::ol().child(items).into_any()
                } else {
                    html::ul().child(items).into_any()
                }
            }
            CommentBlock::Quote(runs) => html::blockquote().child(runs_of(runs)).into_any(),
        })
        .collect()
}

fn runs_of(runs: &[CommentRun]) -> Vec<AnyView> {
    runs.iter()
        .map(|run| match run {
            CommentRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => {
                let mut shown = text.clone().into_any();
                if *emphasis {
                    shown = html::em().child(shown).into_any();
                }
                if *strong {
                    shown = html::strong().child(shown).into_any();
                }
                match link.as_deref().filter(|link| safe_link(link)) {
                    Some(link) => html::a()
                        .href(link.to_owned())
                        .target("_blank")
                        .rel("noopener noreferrer")
                        .child(shown)
                        .into_any(),
                    None => shown,
                }
            }
            CommentRun::Break => html::br().into_any(),
            CommentRun::Mention {
                who: Who::Account(account),
                name,
                in_project: true,
            } => html::a()
                .class("mention")
                .href(route::person(account))
                .child(mentioned(name.as_deref()))
                .into_any(),
            CommentRun::Mention { name, .. } => html::span()
                .class("mention")
                .child(mentioned(name.as_deref()))
                .into_any(),
        })
        .collect()
}
