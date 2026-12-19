use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::service;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// The toggle every member finds above a reading copy: whether you watch it, so you are told of feedback given on it.
/// It shows once it is known whether you do. A change shows at once and goes back where it fails.
pub fn watching_toggle(reading_copy: ReadingCopyId) -> impl IntoView {
    Watching::of(reading_copy).view()
}

/// Whether you watch a reading copy, once it is known.
/// Built once, it asks whether you do.
#[derive(Clone, Copy)]
struct Watching {
    reading_copy: StoredValue<ReadingCopyId>,
    watching: RwSignal<Option<bool>>,
}

impl Watching {
    fn of(reading_copy: ReadingCopyId) -> Self {
        let watched = Self {
            reading_copy: StoredValue::new(reading_copy),
            watching: RwSignal::new(None),
        };
        watched.ask();

        watched
    }

    fn ask(self) {
        let reading_copy = self.reading_copy.get_value();
        leptos::task::spawn_local(async move {
            if let Ok(told) = service::watching(&reading_copy).await {
                _ = self.watching.try_set(Some(told));
            }
        });
    }

    /// Watches the copy, or stops watching it: shown at once, and back as it was where that fails.
    fn toggle(self) {
        let Some(was) = self.watching.get_untracked() else {
            return;
        };
        self.watching.set(Some(!was));
        let reading_copy = self.reading_copy.get_value();
        leptos::task::spawn_local(async move {
            if service::watch(&reading_copy, !was).await.is_err() {
                _ = self.watching.try_set(Some(was));
            }
        });
    }

    fn view(self) -> impl IntoView {
        move || {
            self.watching.get().map(|now| {
                html::button()
                    .r#type("button")
                    .class("watching")
                    .attr("aria-pressed", now.to_string())
                    .attr("title", speech::said("watching-told"))
                    .on(ev::click, move |_| self.toggle())
                    .child((
                        icons::mark(Icon::Watch),
                        html::span().child(speech::said("watching")),
                    ))
            })
        }
    }
}
