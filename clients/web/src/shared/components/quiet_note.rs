use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// How long a note stays once told, or once the pointer or the focus leaves it.
const TOLD_FOR: Duration = Duration::from_secs(8);

/// A note told quietly at the foot of the page. It goes away on its own after a while,
/// though not while the pointer rests on it or the focus is in it, so it can be read to the end.
#[derive(Clone, Copy)]
pub struct QuietNote {
    told: RwSignal<Option<String>>,
    held: RwSignal<bool>,
    waited: StoredValue<u64>,
}

impl QuietNote {
    pub fn none() -> Self {
        Self {
            told: RwSignal::new(None),
            held: RwSignal::new(false),
            waited: StoredValue::new(0),
        }
    }

    pub fn tell(self, saying: String) {
        self.told.set(Some(saying));
        self.held.set(false);
        self.fading();
    }

    pub fn dismiss(self) {
        self.told.set(None);
    }

    pub fn shown(self) -> Option<String> {
        self.told.get()
    }

    fn hold(self) {
        self.held.set(true);
    }

    fn let_go(self) {
        self.held.set(false);
        self.fading();
    }

    /// Lets the note go after a while, unless it is held then, or it was told again or let go of since,
    /// which wait anew.
    fn fading(self) {
        self.waited.update_value(|waited| *waited += 1);
        let waiting = self.waited.get_value();
        _ = set_timeout(
            move || {
                let last = self.waited.try_get_value() == Some(waiting);
                if last && self.held.try_get_untracked() == Some(false) {
                    _ = self.told.try_set(None);
                }
            },
            TOLD_FOR,
        );
    }
}

pub fn quiet_note() -> impl IntoView {
    let note = expect_context::<QuietNote>();

    crate::shared::components::status::status(move || {
        note.shown().map(|saying| {
            html::div()
                .class("quiet-note")
                .on(ev::pointerenter, move |_| note.hold())
                .on(ev::pointerleave, move |_| note.let_go())
                .on(ev::focusin, move |_| note.hold())
                .on(ev::focusout, move |_| note.let_go())
                .child((
                    html::span().child(saying),
                    html::button()
                        .r#type("button")
                        .attr("aria-label", speech::said("problem-dismiss"))
                        .attr("title", speech::said("problem-dismiss"))
                        .on(ev::click, move |_| note.dismiss())
                        .child(icons::mark(Icon::Remove)),
                ))
        })
    })
}
