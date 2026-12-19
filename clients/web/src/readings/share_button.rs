use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests;
use crate::readings::reading_copies::ListedReadingCopy;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// Sharing a copy by links, for an owner or an author: a button that opens the copy's links.
pub fn share_button(chosen: RwSignal<Option<ListedReadingCopy>>) -> impl IntoView {
    let sharing = RwSignal::new(false);
    let done = move || sharing.set(false);

    (
        html::button()
            .r#type("button")
            .class("share-copy")
            .on(ev::click, move |_| sharing.set(true))
            .child((
                icons::mark(Icon::Share),
                html::span().child(speech::said("links-open")),
            )),
        move || {
            sharing.get().then(|| {
                chosen
                    .get_untracked()
                    .map(|copy| guests::links::links_dialog(copy.id, copy.name, done))
            })
        },
    )
}
