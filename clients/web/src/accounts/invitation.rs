use leptos::prelude::*;
use leptos::{IntoView, component, ev, html};
use leptos_router::hooks;

use crate::accounts::{CurrentSession, SignInState, service};
use crate::shared::browser::route;
use crate::shared::components::quiet_note::QuietNote;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

#[component]
pub fn InvitationPage() -> impl IntoView {
    let answer = Answer::to_the_link();

    (
        shell::masthead(None),
        html::main().class("signing-in").child(answer.view()),
    )
}

/// The answer to an invitation opened from its link by someone signed in: accepting it, or declining it
/// once asked whether the project may invite again; either goes on to the workspace.
#[derive(Clone, Copy)]
struct Answer {
    session: CurrentSession,
    token: StoredValue<String>,
    refused: Refused,
    /// Whether declining is being asked about.
    declining: RwSignal<bool>,
    keeping_out: RwSignal<bool>,
    answering: Act<bool>,
}

impl Answer {
    fn to_the_link() -> Self {
        let session = expect_context::<CurrentSession>();
        let note = expect_context::<QuietNote>();
        let speech = expect_context::<Speech>();
        let navigate = hooks::use_navigate();
        let token = StoredValue::new(
            hooks::use_location()
                .hash
                .get_untracked()
                .trim_start_matches('#')
                .to_owned(),
        );
        let refused = Refused::new();
        let keeping_out = RwSignal::new(false);
        let answering = Act::new(move |accepting: bool, here: Here| {
            refused.clear();
            let (token, navigate) = (token.get_value(), navigate.clone());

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
                    Err(failed) => refused.tell(failed),
                }
            }
        });

        Self {
            session,
            token,
            refused,
            declining: RwSignal::new(false),
            keeping_out,
            answering,
        }
    }

    /// Asks about declining, the project not kept out unless ticked.
    fn ask_about_declining(self) {
        self.keeping_out.set(false);
        self.declining.set(true);
    }

    fn view(self) -> impl IntoView {
        let session = self.session;
        let signed_in_as = move || match session.state() {
            SignInState::SignedIn(account) => {
                speech::say_with("invitation-signed-in", &[("email", account.email.into())])
            }
            _ => speech::say_with("invitation-signed-in", &[]),
        };

        (
            html::h1().child(speech::said("invitation-accept-heading")),
            html::p().class("hint").child(signed_in_as),
            self.refused.shown(),
            self.token
                .with_value(|token| !token.is_empty())
                .then_some(move || match self.declining.get() {
                    true => self.asked_about_declining().into_any(),
                    false => self.answers().into_any(),
                }),
        )
    }

    fn answers(self) -> impl IntoView {
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .class("primary")
                .attr("aria-busy", move || self.answering.busy_on(&true))
                .on(ev::click, move |_| self.answering.start(true))
                .child(speech::said("invitation-accept")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.ask_about_declining())
                .child(speech::said("invitation-decline")),
        ))
    }

    /// What the page shows in place of its answers while declining is asked about:
    /// whether the project may invite again, unticked, then declining or going back.
    fn asked_about_declining(self) -> impl IntoView {
        let keeping_out = self.keeping_out;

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
                    .attr("aria-busy", move || self.answering.busy_on(&false))
                    .on(ev::click, move |_| self.answering.start(false))
                    .child(speech::said("invitation-decline")),
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.declining.set(false))
                    .child(speech::said("notice-back")),
            )),
        ))
    }
}

/// Turns the invitation down, then blocks the project it was into from inviting again where asked.
async fn turned_down(token: &str, keeping_out: bool) -> Result<(), ApiError> {
    let into = service::decline_invitation(token).await?;
    match (keeping_out, into) {
        (true, Some(project)) => crate::blocking::service::block_inviting_by(&project).await,
        _ => Ok(()),
    }
}
