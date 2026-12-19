use leptos::prelude::*;
use leptos::{IntoView, ev, html};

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
pub fn where_it_stands<S: Step>(step: RwSignal<S>) -> impl IntoView {
    (
        html::p().class("wizard-step").child(move || {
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
pub fn way_through<S: Step>(
    step: RwSignal<S>,
    close: impl Fn() + Copy + Send + Sync + 'static,
    may_go_on: impl Fn() -> bool + Copy + Send + Sync + 'static,
    finishing: impl Fn() -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    move || {
        let at = step.get();

        html::div().class("dialog-actions").child((
            if at.is_first() {
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("cancel"))
                    .into_any()
            } else {
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| step.set(at.before()))
                    .child(speech::said("wizard-back"))
                    .into_any()
            },
            if at.is_last() {
                finishing()
            } else {
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || !may_go_on())
                    .on(ev::click, move |_| step.set(at.after()))
                    .child(speech::said("wizard-next"))
                    .into_any()
            },
        ))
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
