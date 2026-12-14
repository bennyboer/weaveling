use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, component, ev, html};
use leptos_router::hooks;

use crate::accounts::{CurrentSession, SignInState, service};
use crate::act::{Act, Here};
use crate::http::ApiError;
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::route;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

#[component]
pub fn InvitationPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let note = expect_context::<QuietNote>();
    let speech = expect_context::<Speech>();
    let navigate = hooks::use_navigate();
    let token = hooks::use_location()
        .hash
        .get_untracked()
        .trim_start_matches('#')
        .to_owned();
    let refused = RwSignal::new(None::<ApiError>);
    let asking = RwSignal::new(false);
    let keeping_out = RwSignal::new(false);
    let signed_in_as = move || {
        let mut told = FluentArgs::new();
        if let SignInState::SignedIn(account) = session.state() {
            told.set("email", account.email);
        }

        speech::say_with("invitation-signed-in", &told)
    };
    let answering = {
        let token = token.clone();

        Act::new(move |accepting: bool, here: Here| {
            refused.set(None);
            let (token, navigate) = (token.clone(), navigate.clone());

            async move {
                let answered = if accepting {
                    service::take_up_invitation(&token).await
                } else {
                    crate::accounts::invitation::turned_down(&token, keeping_out.get_untracked())
                        .await
                };
                match answered {
                    Ok(()) => {
                        note.tell(speech.say(if accepting {
                            "invitation-accepted"
                        } else {
                            "invitation-declined"
                        }));
                        if here.still() {
                            navigate(route::WORKSPACE, Default::default());
                        }
                    }
                    Err(failed) => refused.set(Some(failed)),
                }
            }
        })
    };

    (
        shell::masthead(None),
        html::main().class("signing-in").child((
            html::h1().child(speech::said("invitation-accept-heading")),
            html::p().class("hint").child(signed_in_as),
            move || refused.get().map(problem::problem),
            (!token.is_empty()).then_some({
                move || {
                    if asking.get() {
                        crate::accounts::invitation::declining(answering, asking, keeping_out)
                            .into_any()
                    } else {
                        html::div()
                            .class("answers")
                            .child((
                                html::button()
                                    .r#type("button")
                                    .class("primary")
                                    .attr("aria-busy", move || answering.busy_on(&true))
                                    .on(ev::click, move |_| answering.start(true))
                                    .child(speech::said("invitation-accept")),
                                html::button()
                                    .r#type("button")
                                    .on(ev::click, move |_| {
                                        keeping_out.set(false);
                                        asking.set(true);
                                    })
                                    .child(speech::said("invitation-decline")),
                            ))
                            .into_any()
                    }
                }
            }),
        )),
    )
}

/// What the page shows in place of its answers while declining is asked about:
/// whether the project may invite again, unticked, then declining or going back.
fn declining(
    answering: Act<bool>,
    asking: RwSignal<bool>,
    keeping_out: RwSignal<bool>,
) -> impl IntoView {
    html::div().class("declining").child((
        html::p()
            .class("asked")
            .child(speech::said("notice-invitation-decline-asked")),
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || keeping_out.get())
                .on(ev::change, move |event| {
                    keeping_out.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("notice-block-project")),
        )),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .attr("aria-busy", move || answering.busy_on(&false))
                .on(ev::click, move |_| answering.start(false))
                .child(speech::said("invitation-decline")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| asking.set(false))
                .child(speech::said("notice-back")),
        )),
    ))
}

/// Turns the invitation down, then blocks the project it was into from inviting again where asked.
async fn turned_down(token: &str, keeping_out: bool) -> Result<(), ApiError> {
    let into = service::decline_invitation(token).await?;
    match (keeping_out, into) {
        (true, Some(project)) => crate::blocking::service::block_inviting_by(&project).await,
        _ => Ok(()),
    }
}
