use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::guests::service;
use crate::http::ApiError;
use crate::problem;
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
    let forgetting = RwSignal::new(Forgetting::Asking);
    let keeping_out = RwSignal::new(false);
    let deleting_comments = RwSignal::new(false);
    let token = StoredValue::new(token);
    let forget = move |_| {
        forgetting.set(Forgetting::Busy);
        task::spawn_local(async move {
            let forgotten = service::forget_by_link(
                &token.get_value(),
                keeping_out.get_untracked(),
                deleting_comments.get_untracked(),
            )
            .await;
            let shown = match forgotten {
                Ok(()) => Forgetting::Forgotten,
                Err(ApiError::NotFound(_)) => Forgetting::Nowhere,
                Err(failure) => Forgetting::Failed(failure),
            };
            _ = forgetting.try_set(shown);
        });
    };

    crate::guests::forgetting::page(move || match forgetting.get() {
        Forgetting::Asking | Forgetting::Busy => (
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
            crate::guests::forgetting::deleting_comments_choice(deleting_comments),
            html::button()
                .r#type("button")
                .class("danger")
                .attr("aria-busy", move || forgetting.get() == Forgetting::Busy)
                .on(ev::click, forget)
                .child(speech::said("guest-forget-confirm")),
        )
            .into_any(),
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

/// The page a guest comes to once they were forgotten from their menu.
pub fn forgotten_page() -> impl IntoView {
    crate::guests::forgetting::page(crate::guests::forgetting::forgotten)
}

/// Asks the guest signed in to confirm being forgotten, then forgets them.
/// Their sessions end, so they land on the page saying they are forgotten.
/// They may also delete their comments, unticked at first.
pub(crate) fn forget_me_dialog(close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let failed = RwSignal::new(None::<ApiError>);
    let busy = RwSignal::new(false);
    let deleting_comments = RwSignal::new(false);
    let forget = move |_| {
        busy.set(true);
        task::spawn_local(async move {
            match service::forget_me(deleting_comments.get_untracked()).await {
                Ok(()) => _ = window().location().assign(route::GUEST_FORGOTTEN),
                Err(failure) => {
                    _ = busy.try_set(false);
                    _ = failed.try_set(Some(failure));
                }
            }
        });
    };

    crate::dialog::modal(
        Signal::derive(speech::said("guest-forget-title")),
        "guest-forget",
        close,
        (
            html::p()
                .class("hint")
                .child(speech::said("guest-forget-hint")),
            crate::guests::forgetting::deleting_comments_choice(deleting_comments),
            move || failed.get().map(problem::problem),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("cancel")),
                html::button()
                    .r#type("button")
                    .class("danger")
                    .attr("aria-busy", move || busy.get())
                    .on(ev::click, forget)
                    .child(speech::said("guest-forget-confirm")),
            )),
        ),
    )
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
