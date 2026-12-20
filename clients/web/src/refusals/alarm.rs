use std::collections::BTreeSet;

use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::refusals::dialog;
use crate::refusals::model::Refusal;
use crate::refusals::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::networking::live::Subscription;
use crate::speech;

/// The alarm in the masthead of an operator: the refusals given up on, followed live,
/// pulsing and noting when a fresh one comes, and the dialog that lists them.
#[derive(Clone, Copy)]
pub struct Alarm {
    refusals: RwSignal<Vec<Refusal>>,
    heard: StoredValue<BTreeSet<i64>>,
    pulsing: RwSignal<bool>,
    noting: RwSignal<bool>,
    looking: RwSignal<bool>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
}

impl Alarm {
    pub fn in_the_masthead() -> Self {
        let alarm = Self {
            refusals: RwSignal::new(Vec::new()),
            heard: StoredValue::new(BTreeSet::new()),
            pulsing: RwSignal::new(false),
            noting: RwSignal::new(false),
            looking: RwSignal::new(false),
            following: StoredValue::new_local(None),
        };

        let session = expect_context::<CurrentSession>();
        let let_in = Memo::new(move |_| match session.state() {
            SignInState::SignedIn(account) => account.operator,
            SignInState::NoAccounts => true,
            _ => false,
        });
        Effect::new(move |_| {
            alarm.following.set_value(let_in.get().then(|| {
                Subscription::start("refusals", &[], move |_| alarm.ask(), move || alarm.ask())
            }));
        });

        alarm
    }

    fn ask(self) {
        task::spawn_local(async move {
            if let Ok(found) = service::all().await {
                self.arrived(found);
            }
        });
    }

    fn arrived(self, found: Vec<Refusal>) {
        let fresh = self
            .heard
            .with_value(|heard| crate::refusals::alarm::any_fresh(&found, heard));

        self.heard
            .update_value(|heard| heard.extend(found.iter().map(|refusal| refusal.id)));
        if fresh {
            self.pulsing.set(true);
            self.noting.set(!self.looking.get_untracked());
        }
        self.refusals.set(found);
    }

    pub fn refusals(self) -> Vec<Refusal> {
        self.refusals.get()
    }

    fn any(self) -> bool {
        self.refusals.with(|refusals| !refusals.is_empty())
    }

    fn raised(self) -> bool {
        self.refusals
            .with(|refusals| refusals.iter().any(|refusal| !refusal.acknowledged))
    }

    fn is_pulsing(self) -> bool {
        self.pulsing.get()
    }

    fn stop_pulsing(self) {
        self.pulsing.set(false);
    }

    fn is_noting(self) -> bool {
        self.noting.get()
    }

    fn dismiss_note(self) {
        self.noting.set(false);
    }

    fn is_looking(self) -> bool {
        self.looking.get()
    }

    fn start_looking(self) {
        self.noting.set(false);
        self.looking.set(true);
    }

    pub fn stop_looking(self) {
        self.looking.set(false);
    }

    pub fn retry(self, refusal: i64) {
        task::spawn_local(async move {
            if service::retry(refusal).await.is_ok() {
                self.ask();
            }
        });
    }

    pub fn acknowledge(self, refusal: i64) {
        task::spawn_local(async move {
            if service::acknowledge(refusal).await.is_ok() {
                self.ask();
            }
        });
    }
}

impl Alarm {
    pub fn view(self) -> impl IntoView {
        (
            move || {
                self.any().then(|| {
                    html::button()
                        .r#type("button")
                        .class("alarm")
                        .class(("raised", move || self.raised()))
                        .class(("pulsing", move || self.is_pulsing()))
                        .attr("aria-label", speech::said("refusals"))
                        .on(ev::click, move |_| self.start_looking())
                        .on(ev::animationend, move |_| self.stop_pulsing())
                        .child(icons::mark(Icon::Flash))
                })
            },
            crate::shared::components::status::status(move || {
                self.is_noting().then(|| self.note())
            }),
            move || self.is_looking().then(|| dialog::refusals_dialog(self)),
        )
    }

    fn note(self) -> impl IntoView {
        html::div().class("refused-note").child((
            html::span().child(speech::said("alarm-note")),
            html::button()
                .r#type("button")
                .class("show")
                .on(ev::click, move |_| self.start_looking())
                .child(speech::said("alarm-show")),
            html::button()
                .r#type("button")
                .class("dismiss")
                .attr("aria-label", speech::said("problem-dismiss"))
                .on(ev::click, move |_| self.dismiss_note())
                .child(icons::mark(Icon::Remove)),
        ))
    }
}

/// Whether any refusal found is neither acknowledged nor heard of before.
fn any_fresh(found: &[Refusal], heard: &BTreeSet<i64>) -> bool {
    found
        .iter()
        .any(|refusal| !refusal.acknowledged && !heard.contains(&refusal.id))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use time::macros::datetime;

    use super::*;

    fn refusal(id: i64, acknowledged: bool) -> Refusal {
        Refusal {
            id,
            listener: "listener".to_owned(),
            routing: "routing".to_owned(),
            attempts: 3,
            why: "why".to_owned(),
            plainly: None,
            given_up_at: datetime!(2026-12-18 10:00 UTC),
            acknowledged,
            may_be_tried_again: true,
        }
    }

    #[test]
    fn only_a_refusal_neither_acknowledged_nor_heard_before_is_fresh() {
        // given: refusal 1 heard of before
        let heard = BTreeSet::from([1]);

        // expect: it is not fresh again, nor is one acknowledged
        assert!(!any_fresh(&[refusal(1, false), refusal(2, true)], &heard));
        // and: one not heard of before and not acknowledged is
        assert!(any_fresh(&[refusal(1, false), refusal(3, false)], &heard));
    }
}
