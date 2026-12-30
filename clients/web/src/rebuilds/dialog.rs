use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};
use time::Duration;

use crate::rebuilds::chip::Rebuilds;
use crate::rebuilds::model::{Rebuild, Standing, StartedBy};
use crate::rebuilds::service;
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::shared::networking::asking::Asking;
use crate::speech;
use crate::speech::Speech;

pub fn rebuilds_dialog(rebuilds: Rebuilds) -> impl IntoView {
    RebuildsDialog::opened(rebuilds).view()
}

/// The lists an operator looks into, by the feature that keeps them.
/// Those rebuilt now, waiting or failed come first and open; those up to date are folded away.
#[derive(Clone, Copy)]
struct RebuildsDialog {
    rebuilds: Rebuilds,
    found: RwSignal<Option<Vec<Rebuild>>>,
    unfolded: RwSignal<bool>,
}

impl RebuildsDialog {
    fn opened(rebuilds: Rebuilds) -> Self {
        let dialog = Self {
            rebuilds,
            found: RwSignal::new(None),
            unfolded: RwSignal::new(false),
        };
        let asking = Asking::new();

        Effect::new(move |_| {
            rebuilds.told();
            let asked = asking.next();
            task::spawn_local(async move {
                if let Ok(answer) = service::rebuilds().await
                    && asking.is_latest(asked)
                {
                    _ = dialog.found.try_set(Some(answer));
                }
            });
        });

        dialog
    }

    fn view(self) -> impl IntoView {
        let rebuilds = self.rebuilds;

        dialog::modal(
            Signal::derive(speech::said("rebuilds")),
            "rebuilds",
            move || rebuilds.stop_looking(),
            (
                html::p()
                    .class("tagline")
                    .child(speech::said("rebuilds-told")),
                move || self.listed(),
                html::div().class("dialog-actions").child(
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| rebuilds.stop_looking())
                        .child(speech::said("close")),
                ),
            ),
        )
    }

    fn listed(self) -> Option<AnyView> {
        let found = self.found.get()?;
        if found.is_empty() {
            return Some(
                html::p()
                    .class("empty")
                    .child(speech::said("rebuilds-none"))
                    .into_any(),
            );
        }
        let unfolded = self.unfolded.get();
        let up_to_date = found
            .iter()
            .filter(|rebuild| !rebuild.needs_a_look())
            .count();
        let shown: Vec<Rebuild> = found
            .into_iter()
            .filter(|rebuild| unfolded || rebuild.needs_a_look())
            .collect();
        let shown_any = !shown.is_empty();

        Some(
            (
                (up_to_date > 0 && !unfolded && shown.is_empty()).then(|| {
                    html::p().class("all-up-to-date").child(speech::say_with(
                        "rebuilds-all-up-to-date",
                        &[("count", up_to_date.into())],
                    ))
                }),
                crate::rebuilds::model::by_feature(&shown)
                    .into_iter()
                    .map(|(feature, lists)| self.feature(&feature, lists))
                    .collect::<Vec<_>>(),
                (up_to_date > 0).then(|| self.fold(up_to_date, unfolded, !shown_any)),
            )
                .into_any(),
        )
    }

    fn feature(self, feature: &str, lists: Vec<Rebuild>) -> impl IntoView + use<> {
        let account = self.rebuilds.account();

        html::section().class("rebuilt-feature").child((
            html::h3().child(crate::rebuilds::dialog::worded(
                &format!("rebuilds-feature-{feature}"),
                feature,
            )),
            html::ul().class("rebuilt").child(
                lists
                    .into_iter()
                    .map(|rebuild| {
                        crate::rebuilds::dialog::list(rebuild, account.as_deref(), self.rebuilds)
                    })
                    .collect::<Vec<_>>(),
            ),
        ))
    }

    /// The button that shows or hides the lists up to date.
    /// It tells how many more there are only beside other lists, not when all are up to date.
    fn fold(self, up_to_date: usize, unfolded: bool, all_up_to_date: bool) -> impl IntoView {
        html::div().class("rebuilds-fold").child((
            (!unfolded && !all_up_to_date).then(|| {
                html::span().child(speech::say_with(
                    "rebuilds-more-up-to-date",
                    &[("count", up_to_date.into())],
                ))
            }),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    self.unfolded.update(|shown| *shown = !*shown)
                })
                .child(if unfolded {
                    speech::say("rebuilds-hide-them")
                } else {
                    speech::say("rebuilds-show-them")
                }),
        ))
    }
}

/// The words the catalogue holds under a key, or the fallback for a key it holds none for,
/// such as a list added since the catalogue was written.
fn worded(key: &str, fallback: &str) -> String {
    let speech = expect_context::<Speech>();

    if speech.knows(key) {
        speech.say(key)
    } else {
        fallback.to_owned()
    }
}

fn list(rebuild: Rebuild, account: Option<&str>, rebuilds: Rebuilds) -> impl IntoView + use<> {
    let list = rebuild.list.clone();
    let walking = rebuild.standing == Standing::Running;

    html::li().child((
        html::div().class("rebuilt-name").child((
            html::strong().child(crate::rebuilds::dialog::worded(
                &format!("rebuild-of-{}", rebuild.list),
                &rebuild.list,
            )),
            html::span()
                .class("shape")
                .child(crate::rebuilds::dialog::shape(&rebuild)),
        )),
        html::p()
            .class("standing")
            .child(crate::rebuilds::dialog::standing(&rebuild, account)),
        (rebuild.standing == Standing::Running)
            .then(|| crate::rebuilds::dialog::progress(&rebuild)),
        (!rebuild.failed.is_empty()).then(|| crate::rebuilds::dialog::failed(&rebuild)),
        html::div().class("dialog-actions").child(
            html::button()
                .r#type("button")
                .disabled(walking)
                .on(ev::click, move |_| rebuilds.rebuild(list.clone()))
                .child(speech::said("rebuild")),
        ),
    ))
}

fn shape(rebuild: &Rebuild) -> String {
    let kept = rebuild.shape_kept.unwrap_or(0);
    if kept == rebuild.shape_wanted {
        speech::say_with("rebuild-shape", &[("shape", kept.into())])
    } else {
        speech::say_with(
            "rebuild-shape-changing",
            &[
                ("kept", kept.into()),
                ("wanted", rebuild.shape_wanted.into()),
            ],
        )
    }
}

/// How the rebuild stands, who started it and when, in one line.
fn standing(rebuild: &Rebuild, account: Option<&str>) -> String {
    let state = match (&rebuild.standing, rebuild.stuck) {
        (Standing::Running, true) => speech::say("rebuild-stuck"),
        (Standing::Running, false) => speech::say("rebuild-running"),
        (Standing::Waiting { owner }, _) => crate::rebuilds::dialog::waiting(owner),
        (Standing::UpToDate, _) if rebuild.failures > 0 => {
            speech::say_with("rebuild-failures", &[("count", rebuild.failures.into())])
        }
        (Standing::UpToDate, _) => speech::say("rebuild-up-to-date"),
    };
    let Some(started_at) = rebuild.started_at else {
        return state;
    };
    let when = moment::human_time(started_at);
    let started = match &rebuild.started_by {
        StartedBy::Automatically => speech::say_with(
            "rebuild-started-automatically",
            &[
                ("when", when.into()),
                ("shape", rebuild.shape_wanted.into()),
            ],
        ),
        StartedBy::Operator(who) if Some(who.as_str()) == account => {
            speech::say_with("rebuild-started-by-you", &[("when", when.into())])
        }
        StartedBy::Operator(_) => {
            speech::say_with("rebuild-started-by-operator", &[("when", when.into())])
        }
        StartedBy::Nobody => speech::say_with("rebuild-started", &[("when", when.into())]),
    };

    format!("{state} · {started}")
}

/// What a list waits for, in the words its owner has,
/// or in general words for an owner the catalogue holds none for.
fn waiting(owner: &str) -> String {
    let in_general = speech::say_with(
        "rebuild-waiting",
        &[(
            "owner",
            crate::rebuilds::dialog::worded(&format!("rebuilds-feature-{owner}"), owner).into(),
        )],
    );

    crate::rebuilds::dialog::worded(&format!("rebuild-waiting-for-{owner}"), &in_general)
}

fn progress(rebuild: &Rebuild) -> impl IntoView + use<> {
    let percent = rebuild.percent_done();
    let left = rebuild
        .time_left(moment::now())
        .map(crate::rebuilds::dialog::minutes_left);

    (
        html::div()
            .class("rebuild-bar")
            .attr("role", "progressbar")
            .attr("aria-valuemin", "0")
            .attr("aria-valuemax", "100")
            .attr("aria-valuenow", percent.to_string())
            .child(html::span().style(format!("width: {percent}%"))),
        html::div().class("rebuild-meta").child((
            html::span().child(speech::say_with(
                "rebuild-progress",
                &[
                    ("done", rebuild.done.into()),
                    ("about", rebuild.about.into()),
                ],
            )),
            left.map(|left| html::span().child(left)),
        )),
    )
}

fn minutes_left(left: Duration) -> String {
    let minutes = left.whole_minutes().max(1);

    speech::say_with("rebuild-left", &[("minutes", minutes.into())])
}

fn failed(rebuild: &Rebuild) -> impl IntoView + use<> {
    html::details().class("rebuild-failed").child((
        html::summary().child(speech::say_with(
            "rebuild-failed",
            &[("count", rebuild.failures.into())],
        )),
        html::ul().child(
            rebuild
                .failed
                .iter()
                .map(|id| html::li().child(html::code().child(id.clone())))
                .collect::<Vec<_>>(),
        ),
    ))
}
