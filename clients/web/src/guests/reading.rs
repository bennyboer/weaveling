use guests_contract::{SignedInGuestDTO, SubjectDTO, refused};
use leptos::prelude::*;
use leptos::{IntoView, html, task};
use leptos_router::hooks;

use crate::guests::menu;
use crate::guests::model::Subject;
use crate::guests::service;
use crate::readings::reading_copies::ReadingCopyId;
use crate::readings::view;
use crate::shared::browser::route;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem;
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
    GuestReadingPage::asked().view()
}

/// The guest's view, as `guest_reading_page` tells: who reads, once asked.
#[derive(Clone, Copy)]
struct GuestReadingPage {
    reading: RwSignal<Reading>,
}

impl GuestReadingPage {
    fn asked() -> Self {
        let reading = RwSignal::new(Reading::Asking);
        task::spawn_local(async move {
            _ = reading.try_set(match service::signed_in_guest().await {
                Ok(guest) => Reading::AsGuest(guest),
                Err(failure) => {
                    if crate::shared::networking::http::refused_as(&failure, refused::NO_SESSION) {
                        Reading::NoSession
                    } else {
                        Reading::Failed(failure)
                    }
                }
            });
        });

        Self { reading }
    }

    fn view(self) -> impl IntoView {
        move || match self.reading.get() {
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
}

fn as_guest(guest: SignedInGuestDTO) -> impl IntoView {
    let SubjectDTO::ReadingCopy(copy) = guest.subject;

    (
        guest_masthead(guest.name, guest.left_email, guest.consents),
        reading_from_outside(ReadingCopyId::from(copy)),
    )
}

/// A subject shared with the account signed in, named by its kind and its id, read as itself under its own masthead:
/// a reading copy in the guest's view; a kind not known leads nowhere.
#[component]
pub fn SharedSubjectPage() -> impl IntoView {
    let params = hooks::use_params_map();
    let subject = untrack(|| {
        let params = params.read();
        Subject::addressed(
            &params.get("kind").unwrap_or_default(),
            params.get("id").unwrap_or_default(),
        )
    });

    (
        shell::masthead(None),
        match subject {
            Some(Subject::ReadingCopy(copy)) => reading_from_outside(copy).into_any(),
            None => leading_nowhere().into_any(),
        },
    )
}

/// What is read from outside leads nowhere: never there, or gone since.
fn leading_nowhere() -> impl IntoView {
    html::main().class("signing-in guest-page").child((
        html::h1().child(speech::said("guest-nowhere-title")),
        html::p().class("hint").child(speech::said("guest-nowhere")),
    ))
}

/// The guest's view of a copy read from outside its project, or, once the copy is gone, a page saying so.
fn reading_from_outside(copy: ReadingCopyId) -> impl IntoView {
    let copy_gone = RwSignal::new(false);
    let reading_copy = StoredValue::new(copy);

    move || match copy_gone.get() {
        true => leading_nowhere().into_any(),
        false => html::main()
            .child(untrack(|| {
                view::guest_reading_view(reading_copy.get_value(), copy_gone)
            }))
            .into_any(),
    }
}

/// The way into the guest's view, named as the page it stands on asks, perhaps at a piece of feedback.
/// The page is loaded anew, as the guests' pages lie outside the router's routes, which alone change the address.
pub(crate) fn into_reading(named: &'static str, at: Option<String>) -> impl IntoView {
    html::a()
        .href(at.map_or_else(
            || route::GUEST_READING.to_owned(),
            |at| route::guest_reading_at(&at),
        ))
        .rel("external")
        .class("button primary")
        .child(speech::said(named))
}

/// The masthead a guest sees: the wordmark, leading nowhere, as the rest of the instance is not theirs,
/// and their name, opening their menu.
fn guest_masthead(name: String, left_email: bool, consents: Vec<String>) -> impl IntoView {
    html::header().class("masthead guest").child((
        html::span()
            .class("wordmark")
            .child((shell::mark(), html::span().child("Weaveling"))),
        menu::guest_menu(name, left_email, consents),
    ))
}
