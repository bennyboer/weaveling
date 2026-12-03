use fluent_bundle::FluentArgs;
use guests_contract::{CameBackDTO, refused};
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::menu;
use crate::guests::reading;
use crate::guests::service;
use crate::http::ApiError;
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::shell;
use crate::speech;

/// What the page holds of a guest's own link: nothing yet, who came back, or that it leads nowhere or was shut.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Back {
    Asking,
    Welcome(CameBackDTO),
    Nowhere,
    ShutOut,
    Failed(ApiError),
}

/// The page a guest's own link leads to, on any device: welcomed back as themselves, with what they read
/// and the drafts waiting for them; or told the link leads nowhere, or that they were shut out.
pub fn came_back_page(token: String) -> impl IntoView {
    let back = RwSignal::new(Back::Asking);
    task::spawn_local(async move {
        _ = back.try_set(match service::come_back(&token).await {
            Ok(came_back) => Back::Welcome(came_back),
            Err(ApiError::NotFound(_)) => Back::Nowhere,
            Err(ApiError::Rejected(refusal))
                if refusal.kind.as_deref() == Some(refused::SHUT_OUT) =>
            {
                Back::ShutOut
            }
            Err(failure) => Back::Failed(failure),
        });
    });

    (
        shell::masthead(None),
        html::main()
            .class("signing-in guest-page guest-back")
            .child(move || match back.get() {
                Back::Asking => ().into_any(),
                Back::Failed(failure) => problem::problem(failure).into_any(),
                Back::Nowhere => (
                    html::h1().child(speech::said("guest-nowhere-title")),
                    html::p().class("hint").child(speech::said("guest-nowhere")),
                )
                    .into_any(),
                Back::ShutOut => (
                    html::h1().child(speech::said("guest-shut-out-title")),
                    html::p()
                        .class("hint")
                        .child(speech::said("guest-shut-out")),
                )
                    .into_any(),
                Back::Welcome(came_back) => welcome(came_back).into_any(),
            }),
    )
}

/// Welcomes a guest back, with the way into what they read; and, for whoever followed a link not theirs,
/// a way to leave on this device.
fn welcome(came_back: CameBackDTO) -> impl IntoView {
    let note = expect_context::<QuietNote>();
    let mut named = FluentArgs::new();
    named.set("name", came_back.name.clone());
    let mut waiting = FluentArgs::new();
    waiting.set("drafts", came_back.drafts);

    (
        html::h1().child(speech::say_with("guest-welcome-back", &named)),
        html::div().class("reading-now").child((
            html::p()
                .class("label")
                .child(speech::said("guest-reading-now")),
            html::p().class("subject").child(came_back.subject_name),
            (came_back.drafts > 0).then(|| {
                html::p()
                    .class("drafts")
                    .child(speech::say_with("guest-drafts-waiting", &waiting))
            }),
        )),
        html::hr(),
        html::div().class("welcome-actions").child((
            reading::into_reading("guest-go-on-reading"),
            html::button()
                .r#type("button")
                .class("quiet")
                .on(ev::click, move |_| menu::leave(note))
                .child(speech::said("guest-not-you")),
        )),
    )
}
