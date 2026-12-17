use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::service;
use crate::icons;
use crate::icons::Icon;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// The toggle every member finds above a reading copy: whether you watch it, so you are told of feedback given on it.
/// It shows once it is known whether you do. A change shows at once and goes back where it fails.
pub fn watching_toggle(copy: ReadingCopyId) -> impl IntoView {
    let watching = RwSignal::new(None::<bool>);
    {
        let copy = copy.clone();
        leptos::task::spawn_local(async move {
            if let Ok(told) = service::watching(&copy).await {
                _ = watching.try_set(Some(told));
            }
        });
    }
    let copy = StoredValue::new(copy);
    let toggled = move |_| {
        let Some(was) = watching.get_untracked() else {
            return;
        };
        watching.set(Some(!was));
        let copy = copy.get_value();
        leptos::task::spawn_local(async move {
            if service::watch(&copy, !was).await.is_err() {
                _ = watching.try_set(Some(was));
            }
        });
    };

    move || {
        watching.get().map(|now| {
            html::button()
                .r#type("button")
                .class("watching")
                .attr("aria-pressed", now.to_string())
                .attr("title", speech::said("watching-told"))
                .on(ev::click, toggled)
                .child((
                    icons::mark(Icon::Watch),
                    html::span().child(speech::said("watching")),
                ))
        })
    }
}
