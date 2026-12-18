use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task, view};
use leptos_router::components::A;
use time::OffsetDateTime;

use crate::guests::model::JoinedSubject;
use crate::guests::service;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::moment;
use crate::problem;
use crate::readings::left_off::Progress;
use crate::readings::reading_copies::ReadingCopyId;
use crate::route;
use crate::shell;
use crate::speech;

/// Which list the projects page shows: the account's own projects, or what others shared with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    OwnProjects,
    SharedWithYou,
}

/// What an account joined through links, once asked; nothing is asked without accounts, as nobody joins there.
pub fn joined_subjects(
    with_accounts: bool,
) -> RwSignal<Option<Result<Vec<JoinedSubject>, ApiError>>> {
    let joined = RwSignal::new(None);
    if with_accounts {
        task::spawn_local(async move {
            _ = joined.try_set(Some(service::joined().await));
        });
    }

    joined
}

/// How many subjects an account joined, as far as it is known; none while it is asked or where asking failed.
pub fn how_many_joined(
    joined: RwSignal<Option<Result<Vec<JoinedSubject>, ApiError>>>,
) -> Signal<usize> {
    Signal::derive(move || {
        joined.with(|joined| match joined {
            Some(Ok(joined)) => joined.len(),
            Some(Err(_)) | None => 0,
        })
    })
}

/// The heading of the projects page: the list shown and, for an account that joined something shared with it,
/// the other list beside it, to switch to.
pub fn listings(showing: Listing, joined: Signal<usize>) -> impl IntoView {
    move || {
        let joined = joined.get();
        if joined == 0 && showing == Listing::OwnProjects {
            return html::div()
                .class("listings")
                .child(listing(true, route::WORKSPACE, "workspace-heading", None))
                .into_any();
        }

        html::nav()
            .class("listings switching")
            .attr("aria-label", speech::said("shared-listings"))
            .child((
                listing(
                    showing == Listing::OwnProjects,
                    route::WORKSPACE,
                    "workspace-heading",
                    None,
                ),
                listing(
                    showing == Listing::SharedWithYou,
                    route::SHARED_WITH_YOU,
                    "shared-with-you",
                    Some(joined),
                ),
            ))
            .into_any()
    }
}

/// One of the lists: the heading where it is shown, a way to it otherwise.
fn listing(
    shown: bool,
    href: &'static str,
    label: &'static str,
    counted: Option<usize>,
) -> AnyView {
    let counted =
        counted.map(|counted| (" ", html::span().class("count").child(counted.to_string())));
    if shown {
        return html::h1().child((speech::said(label), counted)).into_any();
    }

    view! {
        <A href=href attr:class="listing">
            {speech::said(label)}
            {counted}
        </A>
    }
    .into_any()
}

/// What others shared with an account through links it joined, each a reading copy of their work,
/// the newest joined first; one closed for feedback stays, greyed, to be read.
#[component]
pub fn SharedWithYouPage(with_accounts: bool) -> impl IntoView {
    let joined = joined_subjects(with_accounts);

    (
        shell::masthead(None),
        html::main().child(
            html::div().class("column shared-with-you").child((
                html::div()
                    .class("workspace-heading")
                    .child(listings(Listing::SharedWithYou, how_many_joined(joined))),
                html::p()
                    .class("tagline")
                    .child(speech::said("shared-with-you-tagline")),
                move || match joined.get() {
                    None => html::p()
                        .class("empty")
                        .child(speech::said("loading"))
                        .into_any(),
                    Some(Err(failure)) => problem::problem(failure).into_any(),
                    Some(Ok(joined)) => {
                        if joined.is_empty() {
                            return html::p()
                                .class("empty")
                                .child(speech::said("shared-with-you-empty"))
                                .into_any();
                        }

                        html::ul()
                            .class("shared")
                            .child(joined.into_iter().map(shared_row).collect_view())
                            .into_any()
                    }
                },
            )),
        ),
    )
}

/// A reading copy shared with the account: marked as one, of whose work, who shared it,
/// until when it is open for feedback or since when it is closed, and how far it was read on this device,
/// with a way to mark it read, or not read again.
fn shared_row(joined: JoinedSubject) -> impl IntoView {
    let progress = Progress::of(ReadingCopyId::from(joined.subject.id().to_owned()));
    let closed = joined
        .open_until
        .filter(|until| *until <= moment::now())
        .is_some();
    let mut by = FluentArgs::new();
    let kind = match &joined.shared_by {
        Some(name) => {
            by.set("by", name.clone());
            speech::say_with("shared-reading-copy-by", &by)
        }
        None => speech::say("shared-reading-copy"),
    };
    let named = match &joined.work_name {
        Some(work) => format!("{work} · {}", joined.subject_name),
        None => joined.subject_name.clone(),
    };
    let mut when = FluentArgs::new();
    when.set("day", moment::human_day(joined.joined_at));

    html::li().class(("closed", closed)).child((
        html::span()
            .class("book")
            .attr("aria-hidden", "true")
            .child(icons::mark(Icon::Book)),
        html::div().class("what").child((
            html::span().class("kind").child(kind),
            {
                let href = route::shared_subject(joined.subject.kind(), joined.subject.id());
                view! {
                    <A href=href attr:class="name">
                        {named}
                    </A>
                }
            },
            html::div().class("chips").child((
                open_for_feedback(joined.open_until, closed),
                move || {
                    crate::readings::left_off::how_far(progress.left_off().as_ref())
                        .map(|how_far| html::span().class("chip how-far").child(how_far))
                },
            )),
        )),
        html::div().class("aside").child((
            html::span()
                .class("stamp")
                .child(speech::say_with("shared-joined", &when)),
            html::button()
                .r#type("button")
                .class("turning")
                .on(ev::click, move |_| {
                    if progress.read_to_the_end() {
                        progress.mark_not_read();
                    } else {
                        progress.mark_read();
                    }
                })
                .child(move || {
                    speech::say(if progress.read_to_the_end() {
                        "copy-mark-not-read"
                    } else {
                        "copy-mark-read"
                    })
                }),
        )),
    ))
}

/// Until when the copy is open for feedback, or since when it is closed.
// TODO G7e: the drafts not sent there, as the feedback counts them.
fn open_for_feedback(open_until: Option<OffsetDateTime>, closed: bool) -> impl IntoView {
    let mut told = FluentArgs::new();
    let (class, text) = match open_until {
        Some(until) => {
            told.set("day", moment::human_day(until));
            match closed {
                true => ("chip closed", speech::say_with("shared-closed-on", &told)),
                false => ("chip open", speech::say_with("guest-open-until", &told)),
            }
        }
        None => ("chip open", speech::say("guest-open")),
    };

    html::span().class(class).child(text)
}
