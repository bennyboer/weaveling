use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, view};
use leptos_router::NavigateOptions;
use leptos_router::components::Redirect;

use crate::accounts::{CurrentSession, SignInState, service};
use crate::shared::browser::route;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::speech;

#[component]
pub fn SetUpPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        html::main()
            .class("operating")
            .child(move || match session.state() {
                SignInState::SignedIn(account) => {
                    if !account.operator {
                        return BecomingOperator::for_session(session).view().into_any();
                    }

                    view! { <Redirect path=route::INSTANCE_ACCOUNTS options=replacing() /> }
                        .into_any()
                }
                _ => without_accounts().into_any(),
            }),
    )
}

pub fn replacing() -> NavigateOptions {
    NavigateOptions {
        replace: true,
        ..Default::default()
    }
}

/// The form that makes a signed-in account the operator of this Weaveling instance,
/// with the code the instance printed when it started.
#[derive(Clone, Copy)]
struct BecomingOperator {
    code: RwSignal<String>,
    refused: Refused,
    becoming: Act,
}

impl BecomingOperator {
    fn for_session(session: CurrentSession) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let becoming = Act::new(move |(), _: Here| {
            refused.clear();
            let typed = code.get_untracked();

            async move {
                match service::become_operator(&typed).await {
                    Ok(()) => session.became_operator(),
                    Err(failed) => refused.tell(failed),
                }
            }
        });

        Self {
            code,
            refused,
            becoming,
        }
    }

    fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("operator-become-heading")),
            html::p()
                .class("hint")
                .child(speech::said("operator-become-hint")),
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.becoming.start(());
                })
                .child((
                    self.code_field(),
                    self.refused.shown(),
                    html::button()
                        .r#type("submit")
                        .class("primary")
                        .attr("aria-busy", move || self.becoming.busy())
                        .child(speech::said("operator-become-confirm")),
                )),
        )
    }

    fn code_field(self) -> impl IntoView {
        let code = self.code;

        html::label().class("field").child((
            html::span().child(speech::said("operator-code")),
            html::input()
                .r#type("text")
                .attr("autocomplete", "off")
                .attr("spellcheck", "false")
                .required(true)
                .prop("value", move || code.get())
                .on(ev::input, move |event| code.set(event_target_value(&event))),
        ))
    }
}

pub fn without_accounts() -> impl IntoView {
    (html::p()
        .class("hint")
        .child(speech::said("operator-no-accounts")),)
}
