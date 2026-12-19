use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::blocking::blocked::{BlockedList, Whose};
use crate::blocking::service;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::speech;

/// The public page where an address sees what it blocks, without an account.
/// Without a token it asks for a link to be mailed to the address;
/// behind the link mailed, it lists what the address blocks, each with Allow again.
pub fn blocked_address_page(token: String) -> impl IntoView {
    let shown = if token.is_empty() {
        LinkAsked::by_address().view().into_any()
    } else {
        crate::blocking::address::listed(token).into_any()
    };

    (shell::masthead(None), shown)
}

/// Asks for the link, then says it was mailed, alike for every address.
#[derive(Clone, Copy)]
struct LinkAsked {
    email: RwSignal<String>,
    mailed_to: RwSignal<Option<String>>,
    refused: Refused,
    mailing: Act,
}

impl LinkAsked {
    fn by_address() -> Self {
        let email = RwSignal::new(String::new());
        let mailed_to = RwSignal::new(None::<String>);
        let refused = Refused::new();
        let mailing = Act::new(move |(), _: Here| {
            let to = email.get_untracked();
            refused.clear();

            async move {
                match service::mail_address_link(&to).await {
                    Ok(()) => _ = mailed_to.try_set(Some(to)),
                    Err(failure) => refused.tell(failure),
                }
            }
        });

        Self {
            email,
            mailed_to,
            refused,
            mailing,
        }
    }

    /// Asks for a link to another address, what failed forgotten.
    fn ask_anew(self) {
        self.refused.clear();
        self.mailed_to.set(None);
    }

    fn view(self) -> impl IntoView {
        html::main()
            .class("signing-in blocked-address")
            .child(move || match self.mailed_to.get() {
                None => self.asking_form().into_any(),
                Some(to) => self.mailed(to).into_any(),
            })
    }

    fn asking_form(self) -> impl IntoView {
        (
            html::h1().child(speech::said("blocked-address-title")),
            html::p()
                .class("hint")
                .child(speech::said("blocked-address-hint")),
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.mailing.start(());
                })
                .child((
                    self.email_field(),
                    self.refused.shown(),
                    html::button()
                        .r#type("submit")
                        .class("primary")
                        .attr("aria-busy", move || self.mailing.busy())
                        .child(speech::said("blocked-address-ask")),
                )),
            html::p().class("hint account-instead").child((
                speech::said("blocked-address-account"),
                " ",
                html::a()
                    .attr("href", route::BLOCKED)
                    .child(speech::said("blocked-address-sign-in")),
            )),
        )
    }

    fn email_field(self) -> impl IntoView {
        let email = self.email;

        html::label().class("field").child((
            html::span().child(speech::said("blocked-address-email")),
            html::input()
                .r#type("email")
                .attr("autocomplete", "email")
                .required(true)
                .prop("value", move || email.get())
                .on(ev::input, move |event| {
                    email.set(event_target_value(&event))
                }),
        ))
    }

    /// Says the link was mailed, naming the address typed, whether or not it blocks anything.
    fn mailed(self, to: String) -> impl IntoView {
        (
            html::h1().child(speech::said("blocked-address-mailed-title")),
            html::p().class("hint").child(speech::say_with(
                "blocked-address-mailed",
                &[("address", to.as_str().into())],
            )),
            html::p()
                .class("hint")
                .child(speech::said("blocked-address-mailed-nothing")),
            self.refused.shown(),
            html::div().class("answers").child((
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || self.mailing.busy())
                    .on(ev::click, move |_| self.mailing.start(()))
                    .child(speech::said("blocked-address-mail-again")),
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.ask_anew())
                    .child(speech::said("blocked-address-another")),
            )),
        )
    }
}

/// What the address the token stands for blocks; a link run out or cut short says so.
fn listed(token: String) -> impl IntoView {
    let token = StoredValue::new(token);
    let nowhere = RwSignal::new(false);

    move || {
        if nowhere.get() {
            return crate::blocking::address::run_out().into_any();
        }

        blocks::page(PageFrame {
            style_class: "blocked blocked-address",
            heading: speech::said("blocked-address-listed-title"),
            lead: Some("blocked-address-listed-lead"),
            tabs: (),
            content: BlockedList::of(Whose::Address { token, nowhere }).view(),
        })
        .into_any()
    }
}

/// A link run out, or not whole: it asks for a new one, the page loaded anew without the token.
fn run_out() -> impl IntoView {
    html::main().class("signing-in blocked-address").child((
        html::h1().child(speech::said("blocked-address-nowhere-title")),
        html::p()
            .class("hint")
            .child(speech::said("blocked-address-nowhere")),
        html::a()
            .class("button primary")
            .attr("href", route::BLOCKED_ADDRESS)
            .attr("rel", "external")
            .child(speech::said("blocked-address-ask-anew")),
    ))
}
