use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};

use crate::readings::chosen_to_share::{KEPT_BY_DEFAULT, OPEN_BY_DEFAULT};
use crate::readings::sharing::{KeptFor, OpenFor};
use crate::shared::browser::moment;
use crate::speech;

fn day_written(day: Date) -> String {
    day.format(format_description!("[year]-[month]-[day]"))
        .expect("a day is always written as a date")
}

fn day_read(written: &str) -> Option<Date> {
    Date::parse(written, format_description!("[year]-[month]-[day]")).ok()
}

pub(crate) fn chosen_among<T: Copy + PartialEq + Send + Sync + 'static>(
    named: &'static str,
    choice: RwSignal<T>,
    options: Vec<(&'static str, T)>,
    is: fn(T, T) -> bool,
) -> impl IntoView {
    crate::shared::components::button_group::button_group(
        speech::said(named),
        options
            .into_iter()
            .map(|(label, option)| {
                crate::shared::components::button_group::group_button(
                    Signal::derive(move || is(choice.get(), option)),
                    move || choice.set(option),
                    speech::said(label),
                    None,
                )
            })
            .collect::<Vec<_>>(),
    )
}

pub(crate) fn date_field(
    label: &'static str,
    shown: impl Fn() -> Option<Date> + Send + Sync + 'static,
    chosen: impl Fn(Date) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    move || {
        shown().map(|day| {
            html::label().class("date").child((
                html::span().child(speech::said(label)),
                html::input()
                    .r#type("date")
                    .prop("value", day_written(day))
                    .on(ev::change, move |event| {
                        if let Some(day) = day_read(&event_target_value(&event)) {
                            chosen(day);
                        }
                    }),
            ))
        })
    }
}

pub(crate) fn how_long_open(
    open: RwSignal<OpenFor>,
    today: Date,
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
) -> impl IntoView {
    let until = today + Duration::days(OPEN_BY_DEFAULT);

    html::div().class("field").child((
        html::span()
            .class("label")
            .child(speech::said("share-open")),
        crate::readings::how_long_shared::chosen_among(
            "share-open",
            open,
            vec![
                ("share-open-7", OpenFor::Days(7)),
                ("share-open-30", OpenFor::Days(30)),
                ("share-open-90", OpenFor::Days(90)),
                ("share-open-no-end", OpenFor::NoEnd),
                ("share-open-until", OpenFor::Until(until)),
            ],
            |chosen, option| match (chosen, option) {
                (OpenFor::Until(_), OpenFor::Until(_)) => true,
                (chosen, option) => chosen == option,
            },
        ),
        crate::readings::how_long_shared::date_field(
            "share-open-on",
            move || match open.get() {
                OpenFor::Until(day) => Some(day),
                _ => None,
            },
            move |day| open.set(OpenFor::Until(day)),
        ),
        html::p().class("hint").child(move || match times.get().0 {
            Some(until) => speech::say_with(
                "share-open-hint",
                &[("day", moment::human_day(until).into())],
            ),
            None => speech::say("share-open-hint-no-end"),
        }),
    ))
}

pub(crate) fn how_long_kept(
    kept: RwSignal<KeptFor>,
    today: Date,
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
) -> impl IntoView {
    let on = today + Duration::days(KEPT_BY_DEFAULT);

    html::div().class("field").child((
        html::span()
            .class("label")
            .child(speech::said("share-kept")),
        crate::readings::how_long_shared::chosen_among(
            "share-kept",
            kept,
            vec![
                ("share-kept-90", KeptFor::Days(90)),
                ("share-kept-365", KeptFor::Days(365)),
                ("share-kept-ever", KeptFor::Ever),
                ("share-kept-until", KeptFor::Until(on)),
            ],
            |chosen, option| match (chosen, option) {
                (KeptFor::Until(_), KeptFor::Until(_)) => true,
                (chosen, option) => chosen == option,
            },
        ),
        crate::readings::how_long_shared::date_field(
            "share-kept-on",
            move || match kept.get() {
                KeptFor::Until(day) => Some(day),
                _ => None,
            },
            move |day| kept.set(KeptFor::Until(day)),
        ),
        html::p().class("hint").child(move || match times.get().1 {
            Some(on) => {
                speech::say_with("share-kept-hint", &[("day", moment::human_day(on).into())])
            }
            None => speech::say("share-kept-hint-ever"),
        }),
    ))
}
