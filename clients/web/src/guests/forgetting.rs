use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::service;
use crate::http::ApiError;
use crate::problem;
use crate::problem::Refused;
use crate::route;
use crate::shell;
use crate::speech;

/// What the page shows while a guest is forgotten.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Forgetting {
    Asking,
    Busy,
    Forgotten,
    Nowhere,
    Failed(ApiError),
}

/// The page behind the link in a guest invitation mail.
/// It says what forgetting means, and forgets the guest once they confirm.
/// They may also keep the project from inviting their address again, and delete their comments,
/// both unticked at first.
pub fn forget_page(token: String) -> impl IntoView {
    ForgetPage::by_link(token).view()
}

/// The page that forgets a guest by the link in a mail, as `forget_page` tells:
/// where forgetting stands, and what the guest chose besides.
#[derive(Clone, Copy)]
struct ForgetPage {
    token: StoredValue<String>,
    forgetting: RwSignal<Forgetting>,
    keeping_out: RwSignal<bool>,
    deleting_comments: RwSignal<bool>,
}

impl ForgetPage {
    fn by_link(token: String) -> Self {
        Self {
            token: StoredValue::new(token),
            forgetting: RwSignal::new(Forgetting::Asking),
            keeping_out: RwSignal::new(false),
            deleting_comments: RwSignal::new(false),
        }
    }

    /// Forgets the guest as they chose, and tells how it went.
    fn forget(self) {
        self.forgetting.set(Forgetting::Busy);
        task::spawn_local(async move {
            let forgotten = service::forget_by_link(
                &self.token.get_value(),
                self.keeping_out.get_untracked(),
                self.deleting_comments.get_untracked(),
            )
            .await;
            let shown = match forgotten {
                Ok(()) => Forgetting::Forgotten,
                Err(ApiError::NotFound(_)) => Forgetting::Nowhere,
                Err(failure) => Forgetting::Failed(failure),
            };
            _ = self.forgetting.try_set(shown);
        });
    }

    fn view(self) -> impl IntoView {
        crate::guests::forgetting::page(move || match self.forgetting.get() {
            Forgetting::Asking | Forgetting::Busy => self.asking().into_any(),
            Forgetting::Forgotten => crate::guests::forgetting::forgotten().into_any(),
            Forgetting::Nowhere => (
                html::h1().child(speech::said("guest-nowhere-title")),
                html::p()
                    .class("hint")
                    .child(speech::said("guest-forget-nowhere")),
            )
                .into_any(),
            Forgetting::Failed(failure) => problem::problem(failure).into_any(),
        })
    }

    /// What forgetting means, keeping the address out and deleting the comments, each unticked, and the confirming.
    fn asking(self) -> impl IntoView {
        let keeping_out = self.keeping_out;

        (
            html::h1().child(speech::said("guest-forget-title")),
            html::p()
                .class("hint")
                .child(speech::said("guest-forget-hint")),
            html::div().class("field").child((
                html::label().class("check").child((
                    html::input()
                        .r#type("checkbox")
                        .prop("checked", move || keeping_out.get())
                        .on(ev::change, move |event| {
                            keeping_out.set(event_target_checked(&event))
                        }),
                    html::span().child(speech::said("guest-forget-block")),
                )),
                html::p()
                    .class("hint")
                    .child(speech::said("guest-forget-block-hint")),
            )),
            crate::guests::forgetting::deleting_comments_choice(self.deleting_comments),
            html::button()
                .r#type("button")
                .class("danger")
                .attr("aria-busy", move || {
                    self.forgetting.get() == Forgetting::Busy
                })
                .on(ev::click, move |_| self.forget())
                .child(speech::said("guest-forget-confirm")),
        )
    }
}

/// The page a guest comes to once they were forgotten from their menu.
pub fn forgotten_page() -> impl IntoView {
    crate::guests::forgetting::page(crate::guests::forgetting::forgotten)
}

/// Asks the guest signed in to confirm being forgotten, then forgets them.
/// Their sessions end, so they land on the page saying they are forgotten.
/// They may also delete their comments, unticked at first.
pub(crate) fn forget_me_dialog(close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    ForgetMe::asked().view(close)
}

/// The dialog a guest signed in is forgotten from, as `forget_me_dialog` tells.
#[derive(Clone, Copy)]
struct ForgetMe {
    failed: Refused,
    busy: RwSignal<bool>,
    deleting_comments: RwSignal<bool>,
}

impl ForgetMe {
    fn asked() -> Self {
        Self {
            failed: Refused::new(),
            busy: RwSignal::new(false),
            deleting_comments: RwSignal::new(false),
        }
    }

    /// Forgets the guest, who then lands on the page saying so.
    fn forget(self) {
        self.busy.set(true);
        task::spawn_local(async move {
            match service::forget_me(self.deleting_comments.get_untracked()).await {
                Ok(()) => _ = window().location().assign(route::GUEST_FORGOTTEN),
                Err(failure) => {
                    _ = self.busy.try_set(false);
                    self.failed.tell(failure);
                }
            }
        });
    }

    fn view(self, close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
        crate::dialog::modal(
            Signal::derive(speech::said("guest-forget-title")),
            "guest-forget",
            close,
            (
                html::p()
                    .class("hint")
                    .child(speech::said("guest-forget-hint")),
                crate::guests::forgetting::deleting_comments_choice(self.deleting_comments),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("cancel")),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || self.busy.get())
                        .on(ev::click, move |_| self.forget())
                        .child(speech::said("guest-forget-confirm")),
                )),
            ),
        )
    }
}

/// The box that also deletes the guest's comments, saying what is left of them.
fn deleting_comments_choice(deleting: RwSignal<bool>) -> impl IntoView {
    html::div().class("field").child((
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || deleting.get())
                .on(ev::change, move |event| {
                    deleting.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("guest-forget-comments")),
        )),
        html::p()
            .class("hint")
            .child(speech::said("guest-forget-comments-hint")),
    ))
}

fn page<V: IntoView + 'static>(shown: impl Fn() -> V + Send + Sync + 'static) -> impl IntoView {
    (
        shell::masthead(None),
        html::main()
            .class("signing-in guest-page guest-forget")
            .child(shown),
    )
}

fn forgotten() -> impl IntoView {
    (
        html::h1().child(speech::said("guest-forgotten-title")),
        html::p()
            .class("hint")
            .child(speech::said("guest-forgotten")),
    )
}
