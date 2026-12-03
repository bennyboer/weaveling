use guests_contract::{SignedInGuestDTO, SubjectDTO, refused};
use leptos::prelude::*;
use leptos::{IntoView, html, task};

use crate::guests::menu;
use crate::guests::service;
use crate::http::ApiError;
use crate::problem;
use crate::readings::view;
use crate::route;
use crate::shell;
use crate::speech;

/// What the guest's view holds: nothing yet, the guest reading, or no guest's session on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Reading {
    Asking,
    AsGuest(SignedInGuestDTO),
    NoSession,
    Failed(ApiError),
}

/// The guest's view: the one reading copy a guest joined, under a masthead with their name,
/// and nothing else of the project; or, without a guest's session on this device, a page saying so.
pub fn guest_reading_page() -> impl IntoView {
    let reading = RwSignal::new(Reading::Asking);
    task::spawn_local(async move {
        _ = reading.try_set(match service::signed_in_guest().await {
            Ok(guest) => Reading::AsGuest(guest),
            Err(ApiError::Rejected(refusal))
                if refusal.kind.as_deref() == Some(refused::NO_SESSION) =>
            {
                Reading::NoSession
            }
            Err(failure) => Reading::Failed(failure),
        });
    });

    move || match reading.get() {
        Reading::Asking => ().into_any(),
        Reading::AsGuest(guest) => untrack(|| as_guest(guest)).into_any(),
        Reading::NoSession => (
            shell::masthead(None),
            html::main().class("signing-in guest-page").child((
                html::h1().child(speech::said("guest-no-session-title")),
                html::p()
                    .class("hint")
                    .child(speech::said("guest-no-session")),
            )),
        )
            .into_any(),
        Reading::Failed(failure) => (
            shell::masthead(None),
            html::main()
                .class("signing-in guest-page")
                .child(problem::problem(failure)),
        )
            .into_any(),
    }
}

fn as_guest(guest: SignedInGuestDTO) -> impl IntoView {
    let SubjectDTO::ReadingCopy(copy) = guest.subject;
    let copy_gone = RwSignal::new(false);

    (
        guest_masthead(guest.name, guest.left_email),
        move || match copy_gone.get() {
            true => html::main()
                .class("signing-in guest-page")
                .child((
                    html::h1().child(speech::said("guest-nowhere-title")),
                    html::p().class("hint").child(speech::said("guest-nowhere")),
                ))
                .into_any(),
            false => html::main()
                .child(untrack(|| {
                    view::guest_reading_view(copy.clone(), copy_gone)
                }))
                .into_any(),
        },
    )
}

/// The way into the guest's view, named as the page it stands on asks.
/// The page is loaded anew, as the guests' pages lie outside the router's routes, which alone change the address.
pub(crate) fn into_reading(named: &'static str) -> impl IntoView {
    html::a()
        .href(route::GUEST_READING)
        .rel("external")
        .class("button primary")
        .child(speech::said(named))
}

/// The masthead a guest sees: the wordmark, leading nowhere, as the rest of the instance is not theirs,
/// and their name, opening their menu.
fn guest_masthead(name: String, left_email: bool) -> impl IntoView {
    html::header().class("masthead guest").child((
        html::span()
            .class("wordmark")
            .child((shell::mark(), html::span().child("Weaveling"))),
        menu::guest_menu(name, left_email),
    ))
}
