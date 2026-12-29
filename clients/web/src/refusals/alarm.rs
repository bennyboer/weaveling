use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::refusals::dialog;
use crate::refusals::model::{RefusalsFilter, RefusalsSummary};
use crate::refusals::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::components::toasts::{Answer, Kind, Raised, Toasts};
use crate::shared::networking::live::Subscription;
use crate::speech;
use crate::speech::Speech;

/// The alarm in the masthead of an operator: the refusals given up on, followed live,
/// pulsing and raising an urgent toast when a fresh one comes, and the dialog that lists them.
/// Each time the refusals change, `told` counts up, so the dialog asks for them again.
#[derive(Clone, Copy)]
pub struct Alarm {
    summary: RwSignal<RefusalsSummary>,
    heard_up_to: StoredValue<Option<String>>,
    told: RwSignal<u64>,
    pulsing: RwSignal<bool>,
    toasts: Toasts,
    speech: Speech,
    noted: StoredValue<Option<Raised>>,
    looking: RwSignal<bool>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
}

impl Alarm {
    pub fn in_the_masthead() -> Self {
        let alarm = Self {
            summary: RwSignal::new(RefusalsSummary::default()),
            heard_up_to: StoredValue::new(None),
            told: RwSignal::new(0),
            pulsing: RwSignal::new(false),
            toasts: expect_context::<Toasts>(),
            speech: expect_context::<Speech>(),
            noted: StoredValue::new(None),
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
        on_cleanup(move || alarm.take_back_the_note());

        alarm
    }

    pub fn ask(self) {
        self.told.update(|told| *told += 1);
        task::spawn_local(async move {
            if let Ok(summary) = service::summary().await {
                self.arrived(summary);
            }
        });
    }

    fn arrived(self, summary: RefusalsSummary) {
        let heard_up_to = self.heard_up_to.get_value();
        if crate::refusals::alarm::is_fresh(&summary, heard_up_to.as_deref()) {
            self.pulsing.set(true);
            if !self.looking.get_untracked() {
                self.note();
            }
        }
        self.heard_up_to
            .set_value(heard_up_to.max(summary.newest_not_acknowledged.clone()));
        self.summary.set(summary);
    }

    /// Counts each time the refusals changed, for whoever shows them to ask again.
    pub fn told(self) -> u64 {
        self.told.get()
    }

    fn any(self) -> bool {
        self.summary.with(|summary| summary.any)
    }

    fn raised(self) -> bool {
        self.summary
            .with(|summary| summary.newest_not_acknowledged.is_some())
    }

    fn is_pulsing(self) -> bool {
        self.pulsing.get()
    }

    fn stop_pulsing(self) {
        self.pulsing.set(false);
    }

    /// Raises an urgent toast that points at the alarm, in place of one raised before.
    fn note(self) {
        self.take_back_the_note();
        let speech = self.speech;
        let raised = self.toasts.raise(
            Kind::Urgent,
            Arc::new(move || speech.say("alarm-note")),
            vec![Answer {
                label: Arc::new(move || speech.say("alarm-show")),
                chosen: Arc::new(move || self.start_looking()),
            }],
        );
        self.noted.set_value(Some(raised));
    }

    fn take_back_the_note(self) {
        if let Some(Some(raised)) = self.noted.try_update_value(Option::take) {
            self.toasts.take_back(raised);
        }
    }

    fn is_looking(self) -> bool {
        self.looking.get()
    }

    fn start_looking(self) {
        self.take_back_the_note();
        self.looking.set(true);
    }

    pub fn stop_looking(self) {
        self.looking.set(false);
    }

    pub fn retry(self, refusal: String) {
        task::spawn_local(async move {
            if service::retry(&refusal).await.is_ok() {
                self.ask();
            }
        });
    }

    pub fn let_go(self, refusal: String) {
        task::spawn_local(async move {
            if service::let_go(&refusal).await.is_ok() {
                self.ask();
            }
        });
    }

    pub fn let_go_settled(self, filter: RefusalsFilter) {
        task::spawn_local(async move {
            if service::let_go_settled(&filter).await.is_ok() {
                self.ask();
            }
        });
    }

    pub fn acknowledge(self, refusal: String) {
        task::spawn_local(async move {
            if service::acknowledge(&refusal).await.is_ok() {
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
            move || self.is_looking().then(|| dialog::refusals_dialog(self)),
        )
    }
}

/// Whether a refusal not acknowledged came after the newest heard of before.
/// Refusals are named in the order they come, and one refused again comes as a new one.
fn is_fresh(summary: &RefusalsSummary, heard_up_to: Option<&str>) -> bool {
    summary.newest_not_acknowledged.as_deref() > heard_up_to
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newest(newest_not_acknowledged: Option<&str>) -> RefusalsSummary {
        RefusalsSummary {
            any: true,
            newest_not_acknowledged: newest_not_acknowledged.map(str::to_owned),
        }
    }

    #[test]
    fn only_a_refusal_not_acknowledged_after_the_newest_heard_is_fresh() {
        // given: refusals up to 3 heard of before
        let heard_up_to = Some("refusal_3");

        // expect: none is fresh while the newest not acknowledged is one heard of
        assert!(!is_fresh(&newest(Some("refusal_3")), heard_up_to));
        // and: none while all are acknowledged
        assert!(!is_fresh(&newest(None), heard_up_to));
        // and: one after the newest heard of is
        assert!(is_fresh(&newest(Some("refusal_4")), heard_up_to));
        // and: the first one heard of at all is
        assert!(is_fresh(&newest(Some("refusal_1")), None));
    }
}
