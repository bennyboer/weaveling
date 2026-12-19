use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::act::{Act, Here};
use crate::assets::instance_storage::overview;
use crate::assets::instance_storage::overview::StorageOverview;
use crate::assets::service;
use crate::assets::service::AccountStorage;
use crate::dialog;
use crate::speech;

const MEGABYTE: u64 = 1024 * 1024;
const GIGABYTE: u64 = 1024 * MEGABYTE;

/// The unit a limit is entered in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LimitUnit {
    Megabytes,
    Gigabytes,
}

impl LimitUnit {
    fn bytes(self) -> u64 {
        match self {
            Self::Megabytes => MEGABYTE,
            Self::Gigabytes => GIGABYTE,
        }
    }

    fn named(self) -> &'static str {
        match self {
            Self::Megabytes => "megabytes",
            Self::Gigabytes => "gigabytes",
        }
    }

    fn of(named: &str) -> Self {
        match named {
            "gigabytes" => Self::Gigabytes,
            _ => Self::Megabytes,
        }
    }
}

/// Reads a limit as entered: a number greater than 0, with a point or a comma before its decimals.
/// Returns the limit in bytes, or nothing if the entry is not such a number.
fn limit_entered(amount: &str, unit: LimitUnit) -> Option<u64> {
    let amount: f64 = amount.trim().replace(',', ".").parse().ok()?;
    let bytes = (amount * unit.bytes() as f64).round();

    (amount.is_finite() && bytes >= 1.0 && bytes < u64::MAX as f64).then_some(bytes as u64)
}

/// Shows a limit for editing: in gigabytes from one gigabyte on, else in megabytes.
/// At most two decimals are shown, and trailing zeros are left out.
fn limit_shown(most: u64) -> (String, LimitUnit) {
    let unit = if most >= GIGABYTE {
        LimitUnit::Gigabytes
    } else {
        LimitUnit::Megabytes
    };
    let shown = format!("{:.2}", most as f64 / unit.bytes() as f64);
    let shown = shown.trim_end_matches('0').trim_end_matches('.').to_owned();

    (shown, unit)
}

/// What the limit dialog asks of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Limiting {
    Give(u64),
    TakeBack,
}

/// The dialog that changes the storage limit of an account, or gives it back the default limit.
/// What is entered is read as an amount in a unit, and said to be unreadable where it is no amount.
#[derive(Clone, Copy)]
pub(super) struct LimitDialog {
    overview: StorageOverview,
    name: StoredValue<String>,
    own_limit: bool,
    amount: RwSignal<String>,
    unit: RwSignal<LimitUnit>,
    unreadable: RwSignal<bool>,
    limiting: Act<Limiting>,
}

impl LimitDialog {
    pub(super) fn for_account(account: AccountStorage, overview: StorageOverview) -> Self {
        let (shown, unit) = crate::assets::instance_storage::limit_dialog::limit_shown(
            account.most.unwrap_or(GIGABYTE),
        );
        let id = StoredValue::new(account.account.clone());

        Self {
            overview,
            name: StoredValue::new(overview::named(&account)),
            own_limit: account.own_limit,
            amount: RwSignal::new(shown.replace('.', &speech::say("decimal-point"))),
            unit: RwSignal::new(unit),
            unreadable: RwSignal::new(false),
            limiting: Act::new(move |asked: Limiting, _: Here| {
                let id = id.get_value();
                async move {
                    let done = match asked {
                        Limiting::Give(most) => service::give_limit(&id, most).await,
                        Limiting::TakeBack => service::take_back_limit(&id).await,
                    };
                    match done {
                        Ok(()) => overview.limited(),
                        Err(failed) => overview.refused.tell(failed),
                    }
                }
            }),
        }
    }

    /// Gives the limit entered, unless it cannot be read.
    fn give(self) {
        match crate::assets::instance_storage::limit_dialog::limit_entered(
            &self.amount.get_untracked(),
            self.unit.get_untracked(),
        ) {
            Some(most) => {
                self.unreadable.set(false);
                self.limiting.start(Limiting::Give(most));
            }
            None => self.unreadable.set(true),
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        let name = self.name;
        let heading = Signal::derive(move || {
            let mut args = FluentArgs::new();
            args.set("name", name.get_value());
            speech::say_with_args("instance-storage-limit-heading", &args)
        });

        dialog::modal(
            heading,
            "limiting",
            move || self.overview.stop_limiting(),
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.give();
                })
                .child((
                    html::p()
                        .class("hint")
                        .child(speech::said("instance-storage-limit-hint")),
                    html::div()
                        .class("limit")
                        .child((self.amount_field(), self.unit_field())),
                    move || {
                        self.unreadable.get().then(|| {
                            html::p()
                                .class("problem")
                                .role("alert")
                                .child(speech::said("instance-storage-limit-invalid"))
                        })
                    },
                    self.overview.refused.shown(),
                    self.actions(),
                )),
        )
    }

    fn amount_field(self) -> impl IntoView {
        let amount = self.amount;

        html::label().class("field").child((
            html::span().child(speech::said("instance-storage-limit-amount")),
            html::input()
                .r#type("text")
                .attr("inputmode", "decimal")
                .required(true)
                .prop("value", move || amount.get())
                .on(ev::input, move |event| {
                    amount.set(event_target_value(&event))
                }),
        ))
    }

    fn unit_field(self) -> impl IntoView {
        let unit = self.unit;

        html::label().class("field").child((
            html::span().child(speech::said("instance-storage-limit-unit")),
            html::select()
                .on(ev::change, move |event| {
                    unit.set(LimitUnit::of(&event_target_value(&event)))
                })
                .child(
                    [LimitUnit::Megabytes, LimitUnit::Gigabytes]
                        .into_iter()
                        .map(|each| {
                            html::option()
                                .value(each.named())
                                .selected(move || unit.get() == each)
                                .child(move || {
                                    speech::say(match each {
                                        LimitUnit::Megabytes => "size-unit-megabytes",
                                        LimitUnit::Gigabytes => "size-unit-gigabytes",
                                    })
                                })
                        })
                        .collect_view(),
                ),
        ))
    }

    fn actions(self) -> impl IntoView {
        let limiting = self.limiting;

        html::div().class("dialog-actions").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.overview.stop_limiting())
                .child(speech::said("instance-storage-limit-cancel")),
            self.own_limit.then(|| {
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || limiting.busy_on(&Limiting::TakeBack))
                    .on(ev::click, move |_| limiting.start(Limiting::TakeBack))
                    .child(speech::said("instance-storage-limit-default"))
            }),
            html::button()
                .r#type("submit")
                .attr("aria-busy", move || limiting.busy())
                .child(speech::said("instance-storage-limit-save")),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_read_with_a_point_or_a_comma() {
        // expect: whole and decimal amounts in either unit
        assert_eq!(
            limit_entered("500", LimitUnit::Megabytes),
            Some(500 * MEGABYTE)
        );
        assert_eq!(
            limit_entered(" 1.5 ", LimitUnit::Gigabytes),
            Some(GIGABYTE + GIGABYTE / 2)
        );
        assert_eq!(
            limit_entered("1,5", LimitUnit::Gigabytes),
            Some(GIGABYTE + GIGABYTE / 2)
        );
    }

    #[test]
    fn a_limit_that_is_no_number_above_nothing_is_refused() {
        // expect: nothing, zero, a negative, words and an endless amount are refused
        for entered in ["", "0", "-1", "lots", "inf", "1e400"] {
            assert_eq!(
                limit_entered(entered, LimitUnit::Gigabytes),
                None,
                "{entered}"
            );
        }
    }

    #[test]
    fn a_limit_is_shown_in_gigabytes_from_one_gigabyte_on() {
        // expect: below a gigabyte in megabytes, from one on in gigabytes
        assert_eq!(
            limit_shown(500 * MEGABYTE),
            ("500".to_owned(), LimitUnit::Megabytes)
        );
        assert_eq!(
            limit_shown(GIGABYTE),
            ("1".to_owned(), LimitUnit::Gigabytes)
        );
        assert_eq!(
            limit_shown(GIGABYTE + GIGABYTE / 2),
            ("1.5".to_owned(), LimitUnit::Gigabytes)
        );
    }

    #[test]
    fn a_unit_reads_back_from_its_name() {
        // expect: each unit survives its name
        for unit in [LimitUnit::Megabytes, LimitUnit::Gigabytes] {
            assert_eq!(LimitUnit::of(unit.named()), unit);
        }
    }
}
