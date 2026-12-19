use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::refusals::alarm::Alarm;
use crate::refusals::model::Refusal;
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::speech;

pub fn refusals_dialog(alarm: Alarm) -> impl IntoView {
    dialog::modal(
        Signal::derive(speech::said("refusals")),
        "refusals",
        move || alarm.stop_looking(),
        (
            html::p()
                .class("tagline")
                .child(speech::said("refusals-told")),
            move || {
                let refusals = alarm.refusals();

                if refusals.is_empty() {
                    return html::p()
                        .class("empty")
                        .child(speech::said("refusals-none"))
                        .into_any();
                }

                html::ul()
                    .class("refused")
                    .attr("aria-label", speech::said("refusals-list"))
                    .child(
                        refusals
                            .into_iter()
                            .map(|refusal| refused(refusal, alarm))
                            .collect::<Vec<_>>(),
                    )
                    .into_any()
            },
            html::div().class("dialog-actions").child(
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| alarm.stop_looking())
                    .child(speech::said("close")),
            ),
        ),
    )
}

fn refused(refusal: Refusal, alarm: Alarm) -> impl IntoView {
    let id = refusal.id;
    let may_be_tried_again = refusal.may_be_tried_again;

    html::li()
        .class(("acknowledged", refusal.acknowledged))
        .child((
            html::p().class("plainly").child(
                refusal
                    .plainly
                    .unwrap_or_else(|| speech::say("refusal-wordless")),
            ),
            html::p().class("when").child(speech::say_with(
                "refusal-given-up",
                &[("when", moment::human_time(refusal.given_up_at).into())],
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
            (!may_be_tried_again).then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said("refusal-too-old"))
            }),
            html::div().class("dialog-actions").child((
                may_be_tried_again.then(|| {
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| alarm.retry(id))
                        .child(speech::said("refusal-retry"))
                }),
                (!refusal.acknowledged).then(|| {
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| alarm.acknowledge(id))
                        .child(speech::said("refusal-acknowledge"))
                }),
            )),
        ))
}
