use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::readings::chosen_to_share::{Chosen, What};
use crate::readings::share_dialog::Step;
use crate::shared::browser::moment;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// What the last step sums up, a row each: what is shared, until when it is open, and when it is deleted.
/// Each row leads back to the step it was chosen on.
pub(crate) fn summed_up(chosen: Chosen, step: RwSignal<Step>) -> impl IntoView {
    let what = move || match chosen.what.get() {
        What::Book => speech::say("share-whole"),
        What::Sections => {
            let count = crate::readings::share_summary::held_in(chosen.run.get());
            speech::say_with("share-summary-sections", &[("count", count.into())])
        }
        What::Scenes => {
            let count = crate::readings::share_summary::held_in(chosen.scene_run.get());
            speech::say_with("share-summary-scenes", &[("count", count.into())])
        }
    };
    let open = move || match chosen.times.get().0 {
        Some(until) => moment::human_day(until),
        None => speech::say("share-row-open-no-end"),
    };
    let kept = move || match chosen.times.get().1 {
        Some(on) => moment::human_day(on),
        None => speech::say("share-row-kept-ever"),
    };

    html::ul()
        .class("summary")
        .attr("aria-label", speech::said("share-summary"))
        .child((
            SummaryRow {
                icon: Icon::Book,
                about: "share-row-what",
                chosen: what,
                to: Step::What,
                step,
            }
            .view(),
            SummaryRow {
                icon: Icon::Clock,
                about: "share-row-open",
                chosen: open,
                to: Step::HowLong,
                step,
            }
            .view(),
            SummaryRow {
                icon: Icon::Trash,
                about: "share-row-kept",
                chosen: kept,
                to: Step::HowLong,
                step,
            }
            .view(),
        ))
}

/// One row of the summing up: what it is about, what was chosen, and a way back to the step it was chosen on.
struct SummaryRow<F> {
    icon: Icon,
    about: &'static str,
    /// What was chosen, in words.
    chosen: F,
    /// The step it was chosen on.
    to: Step,
    step: RwSignal<Step>,
}

impl<F: Fn() -> String + Send + Sync + 'static> SummaryRow<F> {
    fn view(self) -> impl IntoView {
        let (to, step) = (self.to, self.step);

        html::li().child(
            html::button()
                .r#type("button")
                .class("back-to")
                .on(ev::click, move |_| step.set(to))
                .child((
                    icons::mark(self.icon),
                    html::span().class("about").child(speech::said(self.about)),
                    html::span().class("chosen").child(self.chosen),
                    html::span()
                        .class("change")
                        .child(speech::said("share-row-change")),
                )),
        )
    }
}

/// How many sections or scenes a run holds.
fn held_in(run: Option<(usize, usize)>) -> usize {
    run.map_or(0, |(first, last)| last - first + 1)
}
