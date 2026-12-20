use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;

use crate::speech;

/// One step of a wizard: something done in steps, one after the other, so each is short enough for a phone.
/// The steps are told in the order they are taken; the wizard goes on and back through them in that order.
pub trait Step: Copy + PartialEq + Send + Sync + 'static {
    /// Every step, in the order they are taken.
    const ALL: &'static [Self];

    /// The message naming the step.
    fn named(self) -> &'static str;

    /// Where the step stands among the others, counted from one.
    fn counted(self) -> usize {
        Self::ALL
            .iter()
            .position(|step| *step == self)
            .unwrap_or_default()
            + 1
    }

    /// The step after this one; the last has none after it, and stays.
    fn after(self) -> Self {
        Self::ALL.get(self.counted()).copied().unwrap_or(self)
    }

    /// The step before this one; the first has none before it, and stays.
    fn before(self) -> Self {
        self.counted()
            .checked_sub(2)
            .and_then(|at| Self::ALL.get(at))
            .copied()
            .unwrap_or(self)
    }

    fn is_first(self) -> bool {
        self.counted() == 1
    }

    fn is_last(self) -> bool {
        self.counted() == Self::ALL.len()
    }
}

/// Which step the wizard is on, told in words, Step 2 of 3 and its name, and drawn as a bar of them all.
/// The words are read out as the step changes, and take the focus where the button pressed to get there is gone.
pub fn where_it_stands<S: Step>(step: RwSignal<S>) -> impl IntoView {
    (
        html::p()
            .class("wizard-step")
            .attr("aria-live", "polite")
            .attr("tabindex", "-1")
            .child(move || {
                let at = step.get();

                speech::say_with(
                    "wizard-step",
                    &[
                        ("step", at.counted().into()),
                        ("count", S::ALL.len().into()),
                        ("named", speech::say(at.named()).into()),
                    ],
                )
            }),
        html::div()
            .class("wizard-bar")
            .attr("aria-hidden", "true")
            .child(
                S::ALL
                    .iter()
                    .map(|each| {
                        let each = *each;

                        html::span().class(move || {
                            if each.counted() <= step.get().counted() {
                                "done"
                            } else {
                                ""
                            }
                        })
                    })
                    .collect::<Vec<_>>(),
            ),
    )
}

/// The way through the wizard: Cancel on the first step and Back on the others, then Next,
/// which goes on only while `may_go_on` holds, and on the last step what `finishing` draws in its place.
/// Back and Next stay the same buttons from step to step, so the focus stays on them;
/// where Next gives way to `finishing`, the focus goes to the words telling the step.
pub fn way_through<S: Step>(
    step: RwSignal<S>,
    close: impl Fn() + Copy + Send + Sync + 'static,
    may_go_on: impl Fn() -> bool + Copy + Send + Sync + 'static,
    finishing: impl Fn() -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    let first = Memo::new(move |_| step.get().is_first());
    let last = Memo::new(move |_| step.get().is_last());

    html::div().class("dialog-actions").child((
        html::button()
            .r#type("button")
            .on(ev::click, move |_| {
                if first.get_untracked() {
                    close();
                } else {
                    step.update(|at| *at = at.before());
                }
            })
            .child(move || speech::say(if first.get() { "cancel" } else { "wizard-back" })),
        move || {
            if last.get() {
                finishing()
            } else {
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || !may_go_on())
                    .on(ev::click, move |event| {
                        step.update(|at| *at = at.after());
                        if step.get_untracked().is_last() {
                            crate::shared::components::wizard::focus_on_the_step(&event);
                        }
                    })
                    .child(speech::said("wizard-next"))
                    .into_any()
            }
        },
    ))
}

/// Puts the focus on the words telling the step, in the dialog the pressed button is in.
fn focus_on_the_step(event: &ev::MouseEvent) {
    let told = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|pressed| pressed.closest("[role=dialog]").ok().flatten())
        .and_then(|dialog| dialog.query_selector(".wizard-step").ok().flatten())
        .and_then(|told| told.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(told) = told {
        _ = told.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Bread {
        Mixing,
        Proving,
        Baking,
    }

    impl Step for Bread {
        const ALL: &'static [Self] = &[Bread::Mixing, Bread::Proving, Bread::Baking];

        fn named(self) -> &'static str {
            "baking"
        }
    }

    #[test]
    fn the_steps_follow_one_another_and_go_back_the_same_way() {
        // expect: each step after the one before it, and back again
        assert_eq!(Bread::Mixing.after(), Bread::Proving);
        assert_eq!(Bread::Proving.after(), Bread::Baking);
        assert_eq!(Bread::Baking.before(), Bread::Proving);
        assert_eq!(Bread::Proving.before(), Bread::Mixing);
    }

    #[test]
    fn the_first_and_last_steps_lead_no_further() {
        // expect: nothing before the first, nothing after the last
        assert_eq!(Bread::Mixing.before(), Bread::Mixing);
        assert_eq!(Bread::Baking.after(), Bread::Baking);
        assert!(Bread::Mixing.is_first() && !Bread::Mixing.is_last());
        assert!(Bread::Baking.is_last() && !Bread::Baking.is_first());
    }

    #[test]
    fn each_step_is_counted_from_one() {
        // expect: the steps counted from one, as the wizard tells them
        assert_eq!(
            Bread::ALL
                .iter()
                .map(|step| step.counted())
                .collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }
}
