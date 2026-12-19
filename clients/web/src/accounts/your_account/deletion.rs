use accounts_contract::refused;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;
use time::{Duration, OffsetDateTime};

use crate::accounts::your_account::{Deleting, YourAccount};
use crate::accounts::{SignInState, service};
use crate::projects::service as projects;
use crate::shared::browser::moment;
use crate::shared::browser::route;
use crate::shared::components::dialog;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::{ApiError, Particular};
use crate::shared::networking::problem::Refused;
use crate::speech;

const KEPT_BEFORE_DELETION: Duration = Duration::days(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ToHandOver {
    id: String,
    name: String,
}

/// The dialog that asks for the password before the account is deleted, and whether its comments go too.
/// Where projects must be handed over first, the page turns to them.
#[derive(Clone, Copy)]
pub(super) struct DeletionAsked {
    your_account: YourAccount,
    password: RwSignal<String>,
    deleting_comments: RwSignal<bool>,
    refused: Refused,
    deletion: Act,
}

impl DeletionAsked {
    pub(super) fn of(your_account: YourAccount) -> Self {
        let password = RwSignal::new(String::new());
        let deleting_comments = RwSignal::new(false);
        let refused = Refused::new();
        let (session, deleting) = (your_account.session, your_account.deleting);
        let deletion = Act::new(move |(), _: Here| {
            refused.clear();
            let typed = password.get_untracked();
            let comments_too = deleting_comments.get_untracked();

            async move {
                match service::ask_deletion(&typed, comments_too).await {
                    Ok(()) => session.state.set(SignInState::SignedOut),
                    Err(failed) => match to_hand_over(&failed) {
                        Some(projects) => {
                            deleting.set(Deleting::HandingOver(named(projects).await))
                        }
                        None => refused.tell(failed),
                    },
                }
            }
        });

        Self {
            your_account,
            password,
            deleting_comments,
            refused,
            deletion,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        let close = move || self.your_account.stop_deleting();
        let until = moment::human_day(OffsetDateTime::now_utc() + KEPT_BEFORE_DELETION);

        dialog::modal(
            Signal::derive(|| speech::say("your-account-delete-question")),
            "deleting-account",
            close,
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.deletion.start(());
                })
                .child((
                    html::p().child(move || {
                        speech::say_with(
                            "your-account-delete-kept",
                            &[("until", until.as_str().into())],
                        )
                    }),
                    html::p()
                        .class("hint")
                        .child(speech::said("your-account-delete-alone")),
                    self.comments_too(),
                    self.password_field(),
                    self.refused.shown(),
                    html::div().class("dialog-actions").child((
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| close())
                            .child(speech::said("your-account-keep")),
                        html::button()
                            .r#type("submit")
                            .class("danger")
                            .attr("aria-busy", move || self.deletion.busy())
                            .child(speech::said("your-account-delete-confirm")),
                    )),
                )),
        )
    }

    fn comments_too(self) -> impl IntoView {
        let deleting_comments = self.deleting_comments;

        html::div().class("field").child((
            html::label().class("check").child((
                html::input()
                    .r#type("checkbox")
                    .prop("checked", move || deleting_comments.get())
                    .on(ev::change, move |event| {
                        deleting_comments.set(event_target_checked(&event))
                    }),
                html::span().child(speech::said("your-account-delete-comments")),
            )),
            html::p()
                .class("hint")
                .child(speech::said("your-account-delete-comments-hint")),
        ))
    }

    fn password_field(self) -> impl IntoView {
        let password = self.password;

        html::label().class("field").child((
            html::span().child(speech::said("your-account-delete-password")),
            html::input()
                .r#type("password")
                .attr("autocomplete", "current-password")
                .required(true)
                .prop("value", move || password.get())
                .on(ev::input, move |event| {
                    password.set(event_target_value(&event))
                }),
        ))
    }
}

pub(super) fn handing_over(
    projects: Vec<ToHandOver>,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    dialog::modal(
        Signal::derive(|| speech::say("your-account-hand-over-heading")),
        "handing-over",
        close,
        (
            html::p().child(speech::said("your-account-hand-over-hint")),
            html::ul().class("to-hand-over").child(
                projects
                    .into_iter()
                    .map(|project| {
                        html::li().child((
                            html::span().child(project.name),
                            view! {
                                <A href=route::members(&project.id)>
                                    {speech::said("your-account-hand-over-members")}
                                </A>
                            },
                        ))
                    })
                    .collect_view(),
            ),
            html::div().class("dialog-actions").child(
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("your-account-hand-over-close")),
            ),
        ),
    )
}

/// Returns the projects that must be handed over first, if that is why the deletion was refused.
fn to_hand_over(failed: &ApiError) -> Option<Vec<String>> {
    let ApiError::Rejected(refusal) = failed else {
        return None;
    };
    if refusal.kind.as_deref() != Some(refused::PROJECTS_TO_HAND_OVER) {
        return None;
    }

    refusal
        .particulars
        .iter()
        .find_map(|(name, particular)| match (name.as_str(), particular) {
            ("projects", Particular::Texts(projects)) => Some(projects.clone()),
            _ => None,
        })
}

/// Returns the projects with their names.
/// A project that is not in the project list is shown by its id instead.
async fn named(ids: Vec<String>) -> Vec<ToHandOver> {
    let listed = projects::list().await.unwrap_or_default();

    ids.into_iter()
        .map(|id| ToHandOver {
            name: listed
                .iter()
                .find(|project| project.id.to_string() == id)
                .map_or_else(|| id.clone(), |project| project.name.clone()),
            id,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::shared::networking::http::Refusal;

    use super::*;

    fn refused_as(kind: &str, particulars: Vec<(String, Particular)>) -> ApiError {
        ApiError::Rejected(Refusal {
            kind: Some(kind.to_owned()),
            detail: kind.to_owned(),
            particulars,
        })
    }

    #[test]
    fn the_projects_to_hand_over_are_read_from_the_refusal_naming_them() {
        // given: a refusal naming two projects to hand over
        let failed = refused_as(
            refused::PROJECTS_TO_HAND_OVER,
            vec![(
                "projects".to_owned(),
                Particular::Texts(vec!["project_1".to_owned(), "project_2".to_owned()]),
            )],
        );

        // expect: those projects are read from it
        assert_eq!(
            to_hand_over(&failed),
            Some(vec!["project_1".to_owned(), "project_2".to_owned()])
        );
    }

    #[test]
    fn any_other_refusal_names_nothing_to_hand_over() {
        // expect: a wrong password names no projects
        assert_eq!(
            to_hand_over(&refused_as(refused::PASSWORD_WRONG, Vec::new())),
            None
        );
    }
}
