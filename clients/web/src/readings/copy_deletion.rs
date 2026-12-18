use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::act::{Act, Here};
use crate::dialog;
use crate::problem::Refused;
use crate::readings::copy_tools::{Asking, Changing};
use crate::readings::service;
use crate::route;
use crate::speech;

/// The dialog a copy is deleted in, which leads back to the live work once it is gone.
#[derive(Clone, Copy)]
pub(crate) struct CopyDeletion {
    asking: RwSignal<Option<Asking>>,
    named: StoredValue<String>,
    failed: Refused,
    deleting: Act,
}

impl CopyDeletion {
    pub(crate) fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let failed = Refused::new();
        let navigate = hooks::use_navigate();
        let named = changing
            .chosen
            .with_untracked(|held| held.as_ref().map(|copy| copy.name.clone()))
            .unwrap_or_default();

        Self {
            asking,
            named: StoredValue::new(named),
            failed,
            deleting: Act::new(move |(), here: Here| {
                let reading_copy = changing.reading_copy();
                let navigate = navigate.clone();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::delete_copy(&reading_copy).await {
                        Ok(()) => {
                            if here.still() {
                                asking.set(None);
                                navigate(
                                    &route::reading(&changing.slug.get_value()),
                                    NavigateOptions::default(),
                                );
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    pub(crate) fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-delete-title")),
            "copy-delete",
            close,
            (
                html::p().child(
                    self.named
                        .with_value(|named| speech::say_about("copy-delete-told", "name", named)),
                ),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("share-cancel")),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || self.deleting.busy())
                        .on(ev::click, move |_| self.deleting.start(()))
                        .child(speech::said("copy-delete-confirm")),
                )),
            ),
        )
    }
}
