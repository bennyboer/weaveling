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
                    .then(crate::blocking::blocked::blocked_projects)
            },
        ),
    )
}

/// The projects the account keeps from inviting it, each with Allow again.
fn blocked_projects() -> impl IntoView {
    let held = RwSignal::new(None::<Vec<BlockedProject>>);
    let refused = RwSignal::new(None::<ApiError>);
    task::spawn_local(async move {
        match service::blocked_projects().await {
            Ok(blocked) => _ = held.try_set(Some(blocked)),
            Err(failure) => _ = refused.try_set(Some(failure)),
        }
    });

    blocks::list_card(
        "blocked-projects",
        speech::said("blocked-projects"),
        (),
        (
            move || refused.get().map(problem::problem),
            move || match held.get() {
                None => ().into_any(),
                Some(blocked) if blocked.is_empty() => html::p()
                    .class("hint")
                    .child(speech::said("blocked-projects-none"))
                    .into_any(),
                Some(blocked) => blocks::rows(
                    blocked
                        .into_iter()
                        .map(|project| {
                            crate::blocking::blocked::blocked_project(project, held, refused)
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
            match service::allow_again(&id.get_value()).await {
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
