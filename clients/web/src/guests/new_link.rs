use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::invitations::{Invitations, Making};
use crate::guests::service;
use crate::shared::components::dialog;
use crate::shared::components::forms;
use crate::speech;

/// A new link: what it is for, how many may join through it, and the password it asks, if any.
#[derive(Clone, Copy)]
pub(crate) struct NewLink {
    invitations: Invitations,
    purpose: RwSignal<String>,
    /// Whether only so many may join through it.
    limited: RwSignal<bool>,
    /// How many may join, as written.
    at_most: RwSignal<String>,
    asking_password: RwSignal<bool>,
    password: RwSignal<String>,
    ready: Memo<bool>,
    making: Action<(), ()>,
}

impl NewLink {
    pub(crate) fn for_invitations(invitations: Invitations) -> Self {
        let purpose = RwSignal::new(String::new());
        let limited = RwSignal::new(false);
        let at_most = RwSignal::new("5".to_owned());
        let asking_password = RwSignal::new(false);
        let password = RwSignal::new(String::new());
        let ready = Memo::new(move |_| {
            let limit =
                at_most.with(|written| crate::guests::new_link::limit_of(limited.get(), written));
            purpose.with(|purpose| {
                password.with(|password| {
                    crate::guests::new_link::ready_to_make(
                        purpose,
                        limit,
                        asking_password.get(),
                        password,
                    )
                })
            })
        });
        let making = Action::new_local(move |(): &()| {
            let copy = invitations.copy.get_value();
            let purpose = purpose.get_untracked();
            let at_most = at_most
                .with_untracked(|written| {
                    crate::guests::new_link::limit_of(limited.get_untracked(), written)
                })
                .flatten();
            let password = asking_password
                .get_untracked()
                .then(|| password.get_untracked());

            async move {
                match service::issue_invitation(&copy, purpose.trim(), at_most, password).await {
                    Ok(made) => invitations.made(made),
                    Err(failure) => invitations.failed.tell(failure),
                }
            }
        });

        Self {
            invitations,
            purpose,
            limited,
            at_most,
            asking_password,
            password,
            ready,
            making,
        }
    }

    pub(crate) fn view(self) -> impl IntoView {
        html::div().class("new-link").child((
            self.purpose_field(),
            self.how_many_field(),
            self.password_field(),
            html::p().class("hint").child(speech::said("links-until")),
            dialog::actions(
                move || self.invitations.making.set(Making::Nothing),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .disabled(move || !self.ready.get())
                    .attr("aria-busy", move || {
                        self.making.pending().get().then_some("true")
                    })
                    .on(ev::click, move |_| _ = self.making.dispatch(()))
                    .child(speech::said("links-make")),
            ),
        ))
    }

    fn purpose_field(self) -> impl IntoView {
        let hint = forms::hint_id();

        html::label().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("links-purpose")),
            html::input()
                .r#type("text")
                .attr("aria-describedby", hint.clone())
                .prop("value", move || self.purpose.get())
                .on(ev::input, move |event| {
                    self.purpose.set(event_target_value(&event))
                }),
            html::span()
                .class("hint")
                .id(hint)
                .child(speech::said("links-purpose-hint")),
        ))
    }

    /// Whether anyone may join through it, or at most so many.
    fn how_many_field(self) -> impl IntoView {
        let limited = self.limited;
        let counted = forms::hint_id();

        html::fieldset().class("field").child((
            html::legend()
                .class("label")
                .child(speech::said("links-how-many")),
            html::div().class("seg").child((
                crate::shared::components::button_group::button_group(
                    speech::said("links-how-many"),
                    (
                        crate::shared::components::button_group::group_button(
                            Signal::derive(move || !limited.get()),
                            move || limited.set(false),
                            speech::said("links-anyone"),
                            None,
                        ),
                        crate::shared::components::button_group::group_button(
                            Signal::derive(move || limited.get()),
                            move || limited.set(true),
                            speech::said("links-at-most"),
                            None,
                        ),
                    ),
                ),
                html::input()
                    .r#type("number")
                    .attr("min", "1")
                    .attr("aria-label", speech::said("links-at-most-count"))
                    .attr("aria-describedby", counted.clone())
                    .class(("unused", move || !limited.get()))
                    .disabled(move || !limited.get())
                    .prop("value", move || self.at_most.get())
                    .on(ev::input, move |event| {
                        self.at_most.set(event_target_value(&event))
                    }),
            )),
            html::span()
                .class("hint")
                .id(counted)
                .child(speech::said("links-counted")),
        ))
    }

    fn password_field(self) -> impl IntoView {
        let asking_password = self.asking_password;
        let once = StoredValue::new(forms::hint_id());

        html::div().class("field").child((
            html::label().class("check").child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || asking_password.get())
                    .on(ev::change, move |event| {
                        asking_password.set(event_target_checked(&event))
                    }),
                speech::said("links-ask-password"),
            )),
            move || {
                asking_password.get().then(|| {
                    (
                        html::input()
                            .r#type("text")
                            .attr("autocomplete", "off")
                            .attr("aria-label", speech::said("links-password-field"))
                            .attr("aria-describedby", once.get_value())
                            .prop("value", move || self.password.get())
                            .on(ev::input, move |event| {
                                self.password.set(event_target_value(&event))
                            }),
                        html::span()
                            .class("hint")
                            .id(once.get_value())
                            .child(speech::said("links-password-once")),
                    )
                })
            },
        ))
    }
}

/// How many may join through a new link: anyone, at most so many as written, or none where what is written is no number.
fn limit_of(limited: bool, at_most: &str) -> Option<Option<u32>> {
    limited.then(|| at_most.trim().parse::<u32>().ok())
}

/// Whether a new link may be made: it says what it is for, at most a number of people above none may join,
/// and a password is given where one is asked.
fn ready_to_make(
    purpose: &str,
    limit: Option<Option<u32>>,
    asking_password: bool,
    password: &str,
) -> bool {
    !purpose.trim().is_empty()
        && limit != Some(None)
        && limit.flatten() != Some(0)
        && (!asking_password || !password.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_read_from_what_is_written_only_where_one_is_chosen() {
        // expect: anyone may join where no limit is chosen, whatever is written
        assert_eq!(limit_of(false, "abc"), None);
        // and: a chosen limit is the number written, or none where it is no number
        assert_eq!(limit_of(true, " 12 "), Some(Some(12)));
        assert_eq!(limit_of(true, "a dozen"), Some(None));
    }

    #[test]
    fn a_new_link_needs_a_purpose_a_limit_above_none_and_a_password_where_one_is_asked() {
        // expect: a purpose alone is enough
        assert!(ready_to_make("Book club", None, false, ""));
        // and: a blank purpose, a limit that is no number or none, or a missing password is not
        assert!(!ready_to_make("  ", None, false, ""));
        assert!(!ready_to_make("Book club", Some(None), false, ""));
        assert!(!ready_to_make("Book club", Some(Some(0)), false, ""));
        assert!(!ready_to_make("Book club", Some(Some(3)), true, ""));
        assert!(ready_to_make("Book club", Some(Some(3)), true, "secret"));
    }
}
