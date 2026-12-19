use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::joining_form::Field;
use crate::guests::service;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// For a guest who joined on another device: their own link sent again to the address they joined with.
/// It answers alike whether the address is known or not, so nobody learns who joined.
pub(crate) fn own_link_again(token: String) -> impl IntoView {
    OwnLinkAgain::for_link(token).view()
}

/// Sending one's own link again, as `own_link_again` tells: whether it is asked for, the address, and whether it went.
#[derive(Clone, Copy)]
struct OwnLinkAgain {
    asking: RwSignal<bool>,
    email: RwSignal<String>,
    sent: RwSignal<bool>,
    refused: Refused,
    sending: Action<(), ()>,
}

impl OwnLinkAgain {
    fn for_link(token: String) -> Self {
        let token = StoredValue::new(token);
        let email = RwSignal::new(String::new());
        let sent = RwSignal::new(false);
        let refused = Refused::new();

        Self {
            asking: RwSignal::new(false),
            email,
            sent,
            refused,
            sending: Action::new_local(move |(): &()| {
                let (token, address) = (token.get_value(), email.get_untracked());
                refused.clear();

                async move {
                    match service::send_own_link_again(&token, address.trim()).await {
                        Ok(()) => _ = sent.try_set(true),
                        Err(failure) => refused.tell(failure),
                    }
                }
            }),
        }
    }

    fn view(self) -> impl IntoView {
        html::section().class("own-link-again").child(move || {
            match (self.asking.get(), self.sent.get()) {
                (false, _) => html::button()
                    .r#type("button")
                    .class("quiet")
                    .on(ev::click, move |_| self.asking.set(true))
                    .child(speech::said("guest-own-link-again"))
                    .into_any(),
                (true, true) => html::p()
                    .class("notice")
                    .role("status")
                    .child(speech::said("guest-own-link-on-its-way"))
                    .into_any(),
                (true, false) => self.form().into_any(),
            }
        })
    }

    fn form(self) -> impl IntoView {
        let email = self.email;

        html::form()
            .on(ev::submit, move |event| {
                event.prevent_default();
                _ = self.sending.dispatch(());
            })
            .child((
                Field {
                    label: "guest-own-link-again-email",
                    hint: Some("guest-own-link-again-hint"),
                    kind: "email",
                    autocomplete: "email",
                    value: email,
                }
                .view(),
                html::button()
                    .r#type("submit")
                    .disabled(move || email.with(|given| given.trim().is_empty()))
                    .attr("aria-busy", move || {
                        self.sending.pending().get().then_some("true")
                    })
                    .child(speech::said("guest-own-link-send")),
                self.refused.shown(),
            ))
    }
}
