use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::Commenting;
use crate::comments::model::ReadingCopyPlace;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;

/// A quiet button beside a section or a scene that begins a comment on it, shown at all times and filled
/// while you have a draft about it, since such a draft is not marked in the text; then it leads to that draft instead.
#[derive(Clone, Copy)]
pub(crate) struct CommentHere {
    place: StoredValue<ReadingCopyPlace>,
    commenting: Commenting,
}

impl CommentHere {
    pub(crate) fn on(place: ReadingCopyPlace, commenting: Commenting) -> Self {
        Self {
            place: StoredValue::new(place),
            commenting,
        }
    }

    /// Whether you have a draft here.
    fn drafted(self) -> bool {
        self.place
            .with_value(|place| self.commenting.drafted_on(place))
    }

    pub(crate) fn view(self, named: String) -> impl IntoView {
        html::button()
            .r#type("button")
            .class("comment-here")
            .class(("drafted", move || self.drafted()))
            .attr("aria-label", named.clone())
            .attr("title", named)
            .on(ev::click, move |_| {
                self.commenting.begin(self.place.get_value())
            })
            .child(icons::mark(Icon::Comment))
    }
}
