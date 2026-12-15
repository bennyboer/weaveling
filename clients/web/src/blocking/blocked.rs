use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::blocking::service;
use crate::blocking::service::{Blocked, BlockedProject};
use crate::blocks;
use crate::http::ApiError;
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::shell;
use crate::speech;

/// Whose blocks are listed: the account's signed in, or an address's,
/// by the token of the link mailed to it, `nowhere` telling once that link leads nowhere.
#[derive(Clone, Copy)]
pub(crate) enum Whose {
    Account,
    Address {
        token: StoredValue<String>,
        nowhere: RwSignal<bool>,
    },
}

/// The page where someone sees what they keep from reaching them, and allows it again.
/// For now that is the projects kept from inviting them.
#[component]
pub fn BlockedPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        blocks::page(
            "blocked",
            speech::said("blocked-heading"),
            Some("blocked-lead"),
            (),
            move || {
                matches!(session.state(), SignInState::SignedIn(_))
                    .then(|| crate::blocking::blocked::blocked_projects(Whose::Account))
            },
        ),
    )
}

/// What the account or the address blocks: the projects kept from inviting, each with Allow again,
/// and mail from the instance, where it is blocked, with Mail me again.
pub(crate) fn blocked_projects(whose: Whose) -> impl IntoView {
    let held = RwSignal::new(None::<Blocked>);
    let refused = RwSignal::new(None::<ApiError>);
    task::spawn_local(async move {
        let found = match whose {
            Whose::Account => service::blocked().await,
            Whose::Address { token, .. } => service::blocked_for_address(&token.get_value()).await,
        };
        match (found, whose) {
            (Ok(blocked), _) => _ = held.try_set(Some(blocked)),
            (Err(ApiError::NotFound(_)), Whose::Address { nowhere, .. }) => {
                _ = nowhere.try_set(true);
            }
            (Err(failure), _) => _ = refused.try_set(Some(failure)),
        }
    });
    let none = match whose {
        Whose::Account => "blocked-projects-none",
        Whose::Address { .. } => "blocked-address-projects-none",
    };

    (
        blocks::list_card(
            "blocked-projects",
            speech::said("blocked-projects"),
            (),
            (
                move || refused.get().map(problem::problem),
                move || match held.get().map(|blocked| blocked.projects) {
                    None => ().into_any(),
                    Some(projects) if projects.is_empty() => {
                        html::p().class("hint").child(speech::said(none)).into_any()
                    }
                    Some(projects) => blocks::rows(
                        projects
                            .into_iter()
                            .map(|project| {
                                crate::blocking::blocked::blocked_project(
                                    project, whose, held, refused,
                                )
                            })
                            .collect_view(),
                    )
                    .into_any(),
                },
            ),
            (),
        ),
        move || {
            held.get()
                .and_then(|blocked| blocked.mail)
                .map(|block| crate::blocking::blocked::blocked_mail(block, whose, held, refused))
        },
    )
}

/// One project kept from inviting, named where it is known, with Allow again.
fn blocked_project(
    project: BlockedProject,
    whose: Whose,
    held: RwSignal<Option<Blocked>>,
    refused: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let note = expect_context::<QuietNote>();
    let id = StoredValue::new(project.id);
    let name = project
        .name
        .unwrap_or_else(|| speech::say("notice-unnamed-project"));
    let allowing = move |_| {
        refused.set(None);
        task::spawn_local(async move {
            match crate::blocking::blocked::allowed_again(whose, &id.get_value()).await {
                Ok(()) => {
                    _ = held.try_update(|held| {
                        if let Some(held) = held {
                            id.with_value(|id| held.projects.retain(|blocked| &blocked.id != id));
                        }
                    });
                    note.tell(speech::say("blocked-projects-allowed"));
                }
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        });
    };

    blocks::row(
        (),
        name,
        speech::said("blocked-projects-hint"),
        (),
        html::button()
            .r#type("button")
            .on(ev::click, allowing)
            .child(speech::said("blocked-projects-allow")),
    )
}

/// Mail from the instance, blocked, with Mail me again.
fn blocked_mail(
    block: String,
    whose: Whose,
    held: RwSignal<Option<Blocked>>,
    refused: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let note = expect_context::<QuietNote>();
    let block = StoredValue::new(block);
    let instance = window().location().host().unwrap_or_default();
    let allowing = move |_| {
        refused.set(None);
        task::spawn_local(async move {
            match crate::blocking::blocked::allowed_again(whose, &block.get_value()).await {
                Ok(()) => {
                    _ = held.try_update(|held| {
                        if let Some(held) = held {
                            held.mail = None;
                        }
                    });
                    note.tell(speech::say("blocked-mail-allowed"));
                }
                Err(failure) => _ = refused.try_set(Some(failure)),
            }
        });
    };

    blocks::list_card(
        "blocked-mail",
        speech::said("blocked-mail"),
        (),
        blocks::rows(blocks::row(
            (),
            speech::say_about("blocked-mail-stopped", "instance", &instance),
            speech::said("blocked-mail-hint"),
            (),
            html::button()
                .r#type("button")
                .on(ev::click, allowing)
                .child(speech::said("blocked-mail-allow")),
        )),
        (),
    )
}

/// Lifts a block of the account, or of the address through its link.
async fn allowed_again(whose: Whose, block: &str) -> Result<(), ApiError> {
    match whose {
        Whose::Account => service::allow_again(block).await,
        Whose::Address { token, .. } => {
            service::allow_again_for_address(&token.get_value(), block).await
        }
    }
}
