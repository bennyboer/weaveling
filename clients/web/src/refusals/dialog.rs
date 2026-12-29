use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::refusals::alarm::Alarm;
use crate::refusals::model::{Refusal, RefusalsFilter, RefusalsFound, RefusingListener, Shown};
use crate::refusals::service;
use crate::shared::browser::moment;
use crate::shared::components::button_group;
use crate::shared::components::dialog;
use crate::shared::networking::act::Act;
use crate::shared::networking::asking::Asking;
use crate::speech;
use crate::speech::Speech;

const PAGE: usize = 20;

pub fn refusals_dialog(alarm: Alarm) -> impl IntoView {
    RefusalsDialog::opened(alarm).view()
}

/// The refusals an operator looks into: filtered by the listener that refused them,
/// only those not acknowledged unless all are asked for, newest first and twenty at a time.
/// Each is tried again or acknowledged on its own, and all the filter matches are tried again at once.
#[derive(Clone, Copy)]
struct RefusalsDialog {
    alarm: Alarm,
    filter: RwSignal<RefusalsFilter>,
    at_most: RwSignal<usize>,
    found: RwSignal<Option<RefusalsFound>>,
    confirming: RwSignal<bool>,
}

impl RefusalsDialog {
    fn opened(alarm: Alarm) -> Self {
        let dialog = Self {
            alarm,
            filter: RwSignal::new(RefusalsFilter::default()),
            at_most: RwSignal::new(PAGE),
            found: RwSignal::new(None),
            confirming: RwSignal::new(false),
        };
        let asking = Asking::new();

        Effect::new(move |_| {
            alarm.told();
            let filter = dialog.filter.get();
            let at_most = dialog.at_most.get();
            let asked = asking.next();
            task::spawn_local(async move {
                if let Ok(answer) = service::found(&filter, at_most).await
                    && asking.is_latest(asked)
                {
                    _ = dialog.found.try_set(Some(answer));
                }
            });
        });

        dialog
    }

    fn view(self) -> impl IntoView {
        let confirming = self.confirming;
        let alarm = self.alarm;
        let trying_all = Act::new(move |filter: RefusalsFilter, here| async move {
            if service::retry_all(&filter).await.is_ok() && here.still() {
                confirming.set(false);
            }
            alarm.ask();
        });

        (
            dialog::modal(
                Signal::derive(speech::said("refusals")),
                "refusals",
                move || {
                    if !confirming.get_untracked() {
                        alarm.stop_looking();
                    }
                },
                (
                    html::p()
                        .class("tagline")
                        .child(speech::said("refusals-told")),
                    self.filters(),
                    move || self.listed(),
                    html::div().class("dialog-actions").child(
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| alarm.stop_looking())
                            .child(speech::said("close")),
                    ),
                ),
            ),
            move || {
                confirming
                    .get()
                    .then(|| self.found.get().map(|found| self.asked(found, trying_all)))
                    .flatten()
            },
        )
    }
    fn filters(self) -> impl IntoView {
        let shown =
            move |shown: Shown| Signal::derive(move || self.filter.with(|f| f.shown == shown));
        let show = move |shown: Shown| {
            move || {
                self.filter.update(|filter| filter.shown = shown);
                self.at_most.set(PAGE);
            }
        };

        html::div().class("refusal-filters").child((
            html::label().child((
                html::span().child(speech::said("refusals-refused-by")),
                html::select()
                    .on(ev::change, move |event| {
                        let picked = event_target_value(&event);
                        self.filter.update(|filter| {
                            filter.listener = (!picked.is_empty()).then_some(picked)
                        });
                        self.at_most.set(PAGE);
                    })
                    .child(move || self.listener_options()),
            )),
            button_group::button_group(
                speech::said("refusals-shown"),
                (
                    button_group::group_button(
                        shown(Shown::NotAcknowledged),
                        show(Shown::NotAcknowledged),
                        speech::said("refusals-not-acknowledged"),
                        None,
                    ),
                    button_group::group_button(
                        shown(Shown::All),
                        show(Shown::All),
                        speech::said("refusals-all"),
                        None,
                    ),
                ),
            ),
        ))
    }

    fn listener_options(self) -> impl IntoView {
        let picked = self.filter.with(|filter| filter.listener.clone());
        let mut listeners = self
            .found
            .with(|found| found.as_ref().map(|found| found.listeners.clone()))
            .unwrap_or_default();
        if let Some(picked) = &picked
            && !listeners
                .iter()
                .any(|listener| &listener.listener == picked)
        {
            listeners.push(RefusingListener {
                listener: picked.clone(),
                refused: 0,
            });
        }
        let in_all = listeners
            .iter()
            .map(|listener| listener.refused)
            .sum::<usize>();

        (
            html::option()
                .value("")
                .selected(picked.is_none())
                .child(speech::say_with(
                    "refusals-every-listener",
                    &[("count", in_all.into())],
                )),
            listeners
                .into_iter()
                .map(|listener| {
                    let chosen = picked.as_ref() == Some(&listener.listener);
                    html::option()
                        .value(listener.listener.clone())
                        .selected(chosen)
                        .child(format!("{} · {}", listener.listener, listener.refused))
                })
                .collect::<Vec<_>>(),
        )
    }

    fn listed(self) -> impl IntoView {
        let found = self.found.get()?;
        if found.refusals.is_empty() {
            return Some(
                html::p()
                    .class("empty")
                    .child(speech::said("refusals-none"))
                    .into_any(),
            );
        }
        let listener = self.filter.with(|filter| filter.listener.clone());

        Some(
            (
                (found.settled > 0).then(|| self.settled(&found)),
                self.band(&found, listener),
                html::ul()
                    .class("refused")
                    .attr("aria-label", speech::said("refusals-list"))
                    .child(
                        found
                            .refusals
                            .iter()
                            .cloned()
                            .map(|refusal| crate::refusals::dialog::refused(refusal, self.alarm))
                            .collect::<Vec<_>>(),
                    ),
                (found.matching > found.refusals.len()).then(|| self.paging(&found)),
            )
                .into_any(),
        )
    }

    fn band(self, found: &RefusalsFound, listener: Option<String>) -> impl IntoView {
        let matching = match listener {
            Some(listener) => speech::say_with(
                "refusals-matching-by",
                &[
                    ("count", found.matching.into()),
                    ("listener", listener.into()),
                ],
            ),
            None => speech::say_with("refusals-matching", &[("count", found.matching.into())]),
        };
        let to_try_again = found.to_try_again();

        html::div().class("refusal-band").child((
            html::p().child((
                html::strong().child(matching),
                (found.too_old > 0).then(|| {
                    (
                        html::br(),
                        speech::say_with("refusals-too-old", &[("count", found.too_old.into())]),
                    )
                }),
            )),
            (to_try_again > 0).then(|| {
                html::button()
                    .r#type("button")
                    .class("primary")
                    .on(ev::click, move |_| self.confirming.set(true))
                    .child(speech::say_with(
                        "refusals-try-all",
                        &[("count", to_try_again.into())],
                    ))
            }),
        ))
    }

    /// The refusals no longer needed, as the list their listener keeps was rebuilt since, let go all at once.
    fn settled(self, found: &RefusalsFound) -> impl IntoView {
        let alarm = self.alarm;

        html::div().class("refusal-band settled").child((
            html::p().child((
                html::strong().child(speech::say_with(
                    "refusals-settled",
                    &[("count", found.settled.into())],
                )),
                " ",
                speech::say("refusals-settled-why"),
            )),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| {
                    alarm.let_go_settled(self.filter.get_untracked())
                })
                .child(speech::say_with(
                    "refusals-let-go-all",
                    &[("count", found.settled.into())],
                )),
        ))
    }

    fn paging(self, found: &RefusalsFound) -> impl IntoView {
        html::div().class("refusal-paging").child((
            html::span().child(speech::say_with(
                "refusals-showing",
                &[
                    ("shown", found.refusals.len().into()),
                    ("count", found.matching.into()),
                ],
            )),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    self.at_most.update(|at_most| *at_most += PAGE)
                })
                .child(speech::said("refusals-more")),
        ))
    }

    fn asked(self, found: RefusalsFound, trying_all: Act<RefusalsFilter>) -> impl IntoView {
        let to_try_again = found.to_try_again();
        let going_back = match self.filter.with(|filter| filter.listener.clone()) {
            Some(listener) => {
                speech::say_with("refusals-try-all-by", &[("listener", listener.into())])
            }
            None => speech::say("refusals-try-all-each"),
        };
        let cancel = move || self.confirming.set(false);

        dialog::modal(
            speech::say_with("refusals-try-all-asked", &[("count", to_try_again.into())]),
            "trying-all",
            cancel,
            (
                html::p().child(going_back),
                (found.too_old > 0).then(|| {
                    html::p().class("hint").child(speech::say_with(
                        "refusals-try-all-too-old",
                        &[("count", found.too_old.into())],
                    ))
                }),
                dialog::actions(
                    cancel,
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .attr("aria-busy", move || trying_all.busy())
                        .on(ev::click, move |_| {
                            trying_all.start(self.filter.get_untracked())
                        })
                        .child(speech::say_with(
                            "refusals-try-all",
                            &[("count", to_try_again.into())],
                        )),
                ),
            ),
        )
    }
}

/// What a listener could not do, in the words the catalogue holds for it,
/// or in general words for a listener it holds none for, such as one taken out since.
fn plainly(listener: &str) -> String {
    let speech = expect_context::<Speech>();
    let worded = format!("refusal-by-{listener}");

    if speech.knows(&worded) {
        speech.say(&worded)
    } else {
        speech.say("refusal-wordless")
    }
}

fn refused(refusal: Refusal, alarm: Alarm) -> impl IntoView {
    let rebuilt_since = refusal.rebuilt_since;
    let may_be_tried_again = refusal.may_be_tried_again && !rebuilt_since;
    let actions = crate::refusals::dialog::actions(&refusal, alarm);

    html::li()
        .class(("acknowledged", refusal.acknowledged))
        .child((
            html::p()
                .class("plainly")
                .child(crate::refusals::dialog::plainly(&refusal.listener)),
            html::p().class("when").child((
                speech::say_with(
                    "refusal-given-up",
                    &[("when", moment::human_time(refusal.given_up_at).into())],
                ),
                rebuilt_since.then(|| {
                    (
                        " · ",
                        html::span()
                            .class("rebuilt-since")
                            .child(speech::said("refusal-rebuilt-since")),
                    )
                }),
            )),
            html::details().child((
                html::summary().child(speech::said("refusal-details")),
                html::dl().child((
                    html::dt().child(speech::said("refusal-listener")),
                    html::dd().child(refusal.listener),
                    html::dt().child(speech::said("refusal-message")),
                    html::dd().child(refusal.routing),
                    html::dt().child(speech::said("refusal-attempts")),
                    html::dd().child(refusal.attempts),
                    html::dt().child(speech::said("refusal-reason")),
                    html::dd().child(html::code().child(refusal.why)),
                )),
            )),
            (!may_be_tried_again && !rebuilt_since).then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("refusal-too-old"))
            }),
            actions,
        ))
}

/// What can be done with a refusal: tried again while it may be, let go once its list was rebuilt since,
/// and acknowledged otherwise.
fn actions(refusal: &Refusal, alarm: Alarm) -> impl IntoView + use<> {
    let (retried, acknowledged, let_go) =
        (refusal.id.clone(), refusal.id.clone(), refusal.id.clone());
    let rebuilt_since = refusal.rebuilt_since;
    let may_be_tried_again = refusal.may_be_tried_again && !rebuilt_since;

    html::div().class("dialog-actions").child((
        may_be_tried_again.then(|| {
            html::button()
                .r#type("button")
                .on(ev::click, move |_| alarm.retry(retried.clone()))
                .child(speech::said("refusal-retry"))
        }),
        rebuilt_since.then(|| {
            html::button()
                .r#type("button")
                .on(ev::click, move |_| alarm.let_go(let_go.clone()))
                .child(speech::said("refusal-let-go"))
        }),
        (!refusal.acknowledged && !rebuilt_since).then(|| {
            html::button()
                .r#type("button")
                .on(ev::click, move |_| alarm.acknowledge(acknowledged.clone()))
                .child(speech::said("refusal-acknowledge"))
        }),
    ))
}
