use fluent_bundle::FluentArgs;
use guests_contract::{CameBackDTO, SubjectDTO, refused};
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::feedback::service as feedback;
use crate::feedback::service::Asked;
use crate::guests::menu;
use crate::guests::reading;
use crate::guests::service;
use crate::http::ApiError;
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::readings::reading_copies::ReadingCopyId;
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
    crate::guests::coming_back::welcome_page("guest-nowhere", None, async move {
        service::come_back(&token).await
    })
}

/// The page a link a mail carried leads to, signing the guest in once: welcomed as on their own link,
/// offered the piece of feedback the link leads to, if any; or told it works no more,
/// as it works once and only for a while.
pub fn signed_in_once_page(token: String, leads_to: Option<String>) -> impl IntoView {
    crate::guests::coming_back::welcome_page("guest-sign-in-nowhere", leads_to, async move {
        service::sign_in_once(&token).await
    })
}

/// Welcomes a guest as the link followed answers, offered the piece of feedback it leads to, if any,
/// or says why it does not let them in, a link leading nowhere told so in the words given.
fn welcome_page(
    nowhere: &'static str,
    leads_to: Option<String>,
    asked: impl Future<Output = Result<CameBackDTO, ApiError>> + 'static,
) -> impl IntoView {
    WelcomePage::asking(nowhere, leads_to, asked).view()
}

/// The page a guest's link leads to, as `welcome_page` tells: what the link answered, once asked.
#[derive(Clone, Copy)]
struct WelcomePage {
    back: RwSignal<Back>,
    /// What a link leading nowhere is told with.
    nowhere: &'static str,
    /// The piece of feedback the link leads to, if any.
    leads_to: StoredValue<Option<String>>,
}

impl WelcomePage {
    fn asking(
        nowhere: &'static str,
        leads_to: Option<String>,
        asked: impl Future<Output = Result<CameBackDTO, ApiError>> + 'static,
    ) -> Self {
        let back = RwSignal::new(Back::Asking);
        task::spawn_local(async move {
            _ = back.try_set(match asked.await {
                Ok(came_back) => Back::Welcome(came_back),
                Err(ApiError::NotFound(_)) => Back::Nowhere,
                Err(failure) => {
                    if crate::http::refused_as(&failure, refused::SHUT_OUT) {
                        Back::ShutOut
                    } else {
                        Back::Failed(failure)
                    }
                }
            });
        });

        Self {
            back,
            nowhere,
            leads_to: StoredValue::new(leads_to),
        }
    }

    fn view(self) -> impl IntoView {
        (
            shell::masthead(None),
            html::main()
                .class("signing-in guest-page guest-back")
                .child(move || match self.back.get() {
                    Back::Asking => ().into_any(),
                    Back::Failed(failure) => problem::problem(failure).into_any(),
                    Back::Nowhere => (
                        html::h1().child(speech::said("guest-nowhere-title")),
                        html::p().class("hint").child(speech::said(self.nowhere)),
                    )
                        .into_any(),
                    Back::ShutOut => (
                        html::h1().child(speech::said("guest-shut-out-title")),
                        html::p()
                            .class("hint")
                            .child(speech::said("guest-shut-out")),
                    )
                        .into_any(),
                    Back::Welcome(came_back) => Welcome::of(&came_back)
                        .view(came_back.subject_name, self.leads_to.get_value())
                        .into_any(),
                }),
        )
    }
}

/// Welcomes a guest back, with the way into what they read, at the piece of feedback the link leads to, if any,
/// and the drafts of theirs waiting there, as the feedback counts them;
/// and, for whoever followed a link not theirs, a way to leave on this device.
#[derive(Clone, Copy)]
struct Welcome {
    name: StoredValue<String>,
    /// How many drafts of theirs wait in what they read.
    waiting: RwSignal<usize>,
    note: QuietNote,
}

impl Welcome {
    fn of(came_back: &CameBackDTO) -> Self {
        let waiting = RwSignal::new(0_usize);
        let SubjectDTO::ReadingCopy(copy) = came_back.subject.clone();
        task::spawn_local(async move {
            let asked = Asked::in_copy(&ReadingCopyId::from(copy));
            if let Ok(drafts) = feedback::drafts(&asked).await {
                _ = waiting.try_set(drafts.len());
            }
        });

        Self {
            name: StoredValue::new(came_back.name.clone()),
            waiting,
            note: expect_context::<QuietNote>(),
        }
    }

    fn view(self, subject_name: String, leads_to: Option<String>) -> impl IntoView {
        let mut named = FluentArgs::new();
        named.set("name", self.name.get_value());

        (
            html::h1().child(speech::say_with_args("guest-welcome-back", &named)),
            html::div().class("reading-now").child((
                html::p()
                    .class("label")
                    .child(speech::said("guest-reading-now")),
                html::p().class("subject").child(subject_name),
                move || self.drafts_waiting(),
            )),
            html::hr(),
            html::div().class("welcome-actions").child((
                reading::into_reading(
                    if leads_to.is_some() {
                        "guest-open-comment"
                    } else {
                        "guest-go-on-reading"
                    },
                    leads_to,
                ),
                html::button()
                    .r#type("button")
                    .class("quiet")
                    .on(ev::click, move |_| menu::leave(self.note))
                    .child(speech::said("guest-not-you")),
            )),
        )
    }

    fn drafts_waiting(self) -> Option<impl IntoView + use<>> {
        let drafts = self.waiting.get();

        (drafts > 0).then(|| {
            let mut told = FluentArgs::new();
            told.set("drafts", drafts);
            html::p()
                .class("drafts")
                .child(speech::say_with_args("guest-drafts-waiting", &told))
        })
    }
}
