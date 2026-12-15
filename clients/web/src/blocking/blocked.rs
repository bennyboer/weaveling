use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::blocking::service;
use crate::blocking::service::BlockedProject;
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

/// The projects kept from inviting the account or the address, each with Allow again.
pub(crate) fn blocked_projects(whose: Whose) -> impl IntoView {
    let held = RwSignal::new(None::<Vec<BlockedProject>>);
    let refused = RwSignal::new(None::<ApiError>);
    task::spawn_local(async move {
        let found = match whose {
            Whose::Account => service::blocked_projects().await,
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

    blocks::list_card(
        "blocked-projects",
        speech::said("blocked-projects"),
        (),
        (
            move || refused.get().map(problem::problem),
            move || match held.get() {
                None => ().into_any(),
                Some(blocked) if blocked.is_empty() => {
                    html::p().class("hint").child(speech::said(none)).into_any()
                }
                Some(blocked) => blocks::rows(
                    blocked
                        .into_iter()
                        .map(|project| {
                            crate::blocking::blocked::blocked_project(project, whose, held, refused)
                        })
                        .collect_view(),
                )
                .into_any(),
            },
        ),
        (),
    )
}

/// One project kept from inviting, named where it is known, with Allow again.
fn blocked_project(
    project: BlockedProject,
    whose: Whose,
    held: RwSignal<Option<Vec<BlockedProject>>>,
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
            let allowed = match whose {
                Whose::Account => service::allow_again(&id.get_value()).await,
                Whose::Address { token, .. } => {
                    service::allow_again_for_address(&token.get_value(), &id.get_value()).await
                }
            };
            match allowed {
                Ok(()) => {
                    _ = held.try_update(|held| {
                        if let Some(held) = held {
                            id.with_value(|id| held.retain(|blocked| &blocked.id != id));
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
