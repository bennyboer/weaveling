use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::readings::copy_tools::{Asking, Changing};
use crate::readings::service;
use crate::shared::components::dialog;
use crate::shared::components::forms;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// The refusals that name a copy's name as what is wrong.
pub(crate) const NAME_REFUSED: &[&str] = &[
    readings_contract::refused::NAME_BLANK,
    readings_contract::refused::NAME_CONTROL_CHARACTER,
    readings_contract::refused::NAME_TOO_LONG,
];

/// The dialog a copy is renamed in.
#[derive(Clone, Copy)]
pub(crate) struct CopyRenaming {
    asking: RwSignal<Option<Asking>>,
    name: RwSignal<String>,
    failed: Refused,
    renaming: Act,
}

impl CopyRenaming {
    pub(crate) fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let name = RwSignal::new(
            changing
                .chosen
                .with_untracked(|held| held.as_ref().map(|copy| copy.name.clone()))
                .unwrap_or_default(),
        );
        let failed = Refused::new();

        Self {
            asking,
            name,
            failed,
            renaming: Act::new(move |(), here: Here| {
                let reading_copy = changing.reading_copy();
                let named = name.get_untracked();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::rename_copy(&reading_copy, named.trim()).await {
                        Ok(renamed) => {
                            if here.still() {
                                changing.changed(renamed);
                                asking.set(None);
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    fn unnamed(self) -> bool {
        self.name.with(|named| named.trim().is_empty())
    }

    pub(crate) fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-rename-title")),
            "copy-rename",
            close,
            (
                html::label().class("field").child((
                    html::span()
                        .class("label")
                        .child(speech::said("share-name")),
                    html::input()
                        .r#type("text")
                        .attr(
                            "aria-invalid",
                            forms::invalid_when(
                                self.failed,
                                crate::readings::copy_renaming::NAME_REFUSED,
                            ),
                        )
                        .prop("value", move || self.name.get())
                        .on(ev::input, move |event| {
                            self.name.set(event_target_value(&event))
                        })
                        .on(ev::keydown, move |event| {
                            if event.key() == "Enter" && !self.unnamed() {
                                self.renaming.start(());
                            }
                        }),
                )),
                self.failed.shown(),
                dialog::actions(
                    close,
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || self.unnamed())
                        .attr("aria-busy", move || self.renaming.busy())
                        .on(ev::click, move |_| self.renaming.start(()))
                        .child(speech::said("copy-rename-confirm")),
                ),
            ),
        )
    }
}
