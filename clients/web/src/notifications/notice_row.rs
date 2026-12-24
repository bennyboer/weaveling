use fluent_bundle::FluentValue;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use time::format_description::well_known::Rfc3339;

use crate::notifications::notice::{InvitedInto, News, Told, Undelivered};
use crate::notifications::noticed::Noticed;
use crate::shared::browser::moment;
use crate::shared::browser::route;
use crate::shared::components::avatar;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::Speech;

/// A notice in the bell: who it is from, what it says with its names set apart, how long ago,
/// what it leads to, and its Dismiss; one that leads somewhere is put away once it is followed,
/// and the bell closed with `leaving`.
/// A shared copy is joined on a page outside the router's routes, so its link loads the page afresh.
/// What a project shared also offers to keep the project from inviting again, asked in place.
pub fn row(noticed: Noticed, news: News, leaving: impl Fn() + Clone + 'static) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let noted_at = news.noted_at;
    let id = StoredValue::new(news.id.clone());
    let asked = Memo::new(move |_| id.with_value(|id| noticed.asking_about_blocking(id)));
    let leads_to = crate::notifications::notice_row::leads_to(&news.told);
    let shared_by = match &news.told {
        Told::SharedWithYou { project, .. } => Some(project.clone()),
        _ => None,
    };
    let loaded_afresh = shared_by.is_some().then_some("external");
    let lead = crate::notifications::notice_row::lead(&news);
    let said = move || crate::notifications::names_set_apart::emphasised(&said(speech, &news));

    html::li().class("notice").child((
        lead,
        html::div().class("body").child((
            html::p().class("said").child(said),
            html::time()
                .class("when")
                .attr("datetime", noted_at.format(&Rfc3339).unwrap_or_default())
                .attr("title", moment::human_time(noted_at))
                .child(moment::how_long_ago(noted_at)),
            leads_to.map(|(href, words)| {
                html::a()
                    .class("button act primary")
                    .href(href)
                    .attr("rel", loaded_afresh)
                    .on(ev::click, move |_| {
                        noticed.dismiss(id.get_value());
                        leaving();
                    })
                    .child(speech::said(words))
            }),
            shared_by.map(|project| {
                crate::notifications::notice_row::blocking_offered(noticed, id, project, asked)
            }),
        )),
        move || (!asked.get()).then(|| crate::notifications::notice_row::dismissing(noticed, id)),
    ))
}

/// Who a notice is from: their avatar, or a mark for a notice from nobody named or for what went wrong.
fn lead(news: &News) -> AnyView {
    match (&news.told, &news.by, &news.by_name) {
        (Told::NotDelivered { .. }, _, _) => crate::notifications::notice_row::marked("alarm"),
        (_, Some(by), Some(name)) => avatar::avatar(by, Some(name), None).into_any(),
        _ => crate::notifications::notice_row::marked("quiet"),
    }
}

/// What a notice of something shared offers: to keep its project from inviting again, asked in place.
fn blocking_offered(
    noticed: Noticed,
    id: StoredValue<String>,
    project: String,
    asked: Memo<bool>,
) -> impl IntoView {
    let shared_by = StoredValue::new(project);

    move || {
        if asked.get() {
            crate::notifications::notice_row::asking_before_blocking(noticed, id, shared_by)
                .into_any()
        } else {
            html::button()
                .r#type("button")
                .class("blocking-offer")
                .on(ev::click, move |_| {
                    noticed.ask_about_blocking(id.get_value())
                })
                .child(speech::said("notice-block-offer"))
                .into_any()
        }
    }
}

fn dismissing(noticed: Noticed, id: StoredValue<String>) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("dismiss")
        .attr("aria-label", speech::said("problem-dismiss"))
        .attr("title", speech::said("problem-dismiss"))
        .attr("aria-busy", move || {
            id.with_value(|id| noticed.dismissing(id))
        })
        .on(ev::click, move |_| noticed.dismiss(id.get_value()))
        .child(icons::mark(Icon::Remove))
}

/// Where a notice leads, and the words of the button there; a changed role leads nowhere.
fn leads_to(told: &Told) -> Option<(String, &'static str)> {
    match told {
        Told::RoleChanged { .. } => None,
        Told::Mentioned {
            project,
            feedback,
            subject,
        } => Some((
            subject.as_ref().map_or_else(
                || route::feedback_piece(project, feedback),
                |subject| route::shared_subject_at(subject.kind(), subject.id(), feedback),
            ),
            "notice-mentioned-open",
        )),
        Told::SharedWithYou { token, .. } => {
            Some((route::shared_link(token), "notice-shared-read"))
        }
        Told::FeedbackGiven { project, copy, .. } => {
            Some((route::reading_copy(project, copy), "notice-feedback-open"))
        }
        Told::Replied {
            project,
            feedback,
            subject,
            ..
        } => Some((
            subject.as_ref().map_or_else(
                || route::feedback_piece(project, feedback),
                |subject| route::shared_subject_at(subject.kind(), subject.id(), feedback),
            ),
            "notice-replied-open",
        )),
        Told::NotDelivered {
            undelivered: Undelivered::SharedWithYou { project, copy },
            ..
        } => Some((
            route::reading_copy(project, copy),
            "notice-not-delivered-open-copy",
        )),
        Told::NotDelivered {
            undelivered: Undelivered::Invited(InvitedInto::Project { project }),
            ..
        } => Some((
            route::members_invited(project),
            "notice-not-delivered-open-invitations",
        )),
        Told::NotDelivered {
            undelivered: Undelivered::Invited(InvitedInto::Instance),
            ..
        } => Some((
            route::INSTANCE_INVITATIONS.to_owned(),
            "notice-not-delivered-open-invitations",
        )),
    }
}

/// How much feedback a submission held, as a notice of it says: its comments, its remarks, or both.
fn given(speech: Speech, comments: u32, remarks: u32) -> String {
    let counted =
        |message: &'static str, count: u32| speech.say_with(message, &[("count", count.into())]);
    match (comments, remarks) {
        (_, 0) => counted("notice-feedback-given-comments", comments),
        (0, _) => counted("notice-feedback-given-remarks", remarks),
        _ => speech.say_with(
            "notice-feedback-given-both",
            &[
                (
                    "comments",
                    counted("notice-feedback-given-comments", comments).into(),
                ),
                (
                    "remarks",
                    counted("notice-feedback-given-remarks", remarks).into(),
                ),
            ],
        ),
    }
}

/// Stands for a notice from nobody named: a bell, quiet, or a mark for what went wrong.
pub(super) fn marked(how: &'static str) -> AnyView {
    html::span()
        .class(format!("avatar marked {how}"))
        .attr("aria-hidden", "true")
        .child(icons::mark(match how {
            "alarm" => Icon::Hollow,
            _ => Icon::Bell,
        }))
        .into_any()
}

/// What a notice of something shared asks in place of its Dismiss before keeping its project
/// from inviting again: doing so, which dismisses the notice too, or going back.
fn asking_before_blocking(
    noticed: Noticed,
    id: StoredValue<String>,
    shared_by: StoredValue<String>,
) -> impl IntoView {
    html::div().class("declining").child((
        html::p()
            .class("asked")
            .child(speech::said("notice-block-asked")),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    noticed.block_and_dismiss(id.get_value(), shared_by.get_value())
                })
                .child(speech::said("notice-block-confirm")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| noticed.back_from_blocking())
                .child(speech::said("notice-back")),
        )),
    ))
}

/// What a notice says, naming whoever and wherever it can.
fn said(speech: Speech, news: &News) -> String {
    let mut told: Vec<(&str, FluentValue<'_>)> = vec![(
        "project",
        news.project_name
            .as_deref()
            .map_or_else(
                || speech.say("notice-unnamed-project"),
                crate::notifications::names_set_apart::named,
            )
            .into(),
    )];
    if let Some(by) = &news.by_name {
        let by = crate::notifications::names_set_apart::named(by);
        let by = match news.by_a_guest {
            true => speech.say_with("feedback-giver-guest", &[("name", by.into())]),
            false => by,
        };
        told.push(("by", by.into()));
    }
    let shared = match &news.told {
        Told::NotDelivered { .. } => "notice-not-delivered-shared-copy",
        _ => "notice-shared-copy",
    };
    told.push(("comment", speech.say("notice-mentioned-comment").into()));
    told.push(("copy", speech.say(shared).into()));
    told.push((
        "invitations",
        speech.say("notice-not-delivered-invitations").into(),
    ));
    let message = match &news.told {
        Told::NotDelivered { to, undelivered } => {
            told.push((
                "to",
                crate::notifications::names_set_apart::named(to).into(),
            ));
            crate::notifications::notice_row::not_delivered(undelivered)
        }
        Told::FeedbackGiven {
            comments, remarks, ..
        } => {
            told.push((
                "given",
                crate::notifications::notice_row::given(speech, *comments, *remarks).into(),
            ));
            by_or_not(news, "notice-feedback-given-by", "notice-feedback-given")
        }
        Told::RoleChanged { role } => {
            told.push(("role", role.named().into()));
            by_or_not(news, "notice-role-changed-by", "notice-role-changed")
        }
        Told::Mentioned { .. } => by_or_not(news, "notice-mentioned-by", "notice-mentioned"),
        Told::Replied { .. } => by_or_not(news, "notice-replied-by", "notice-replied"),
        Told::SharedWithYou { .. } => by_or_not(news, "notice-shared-by", "notice-shared"),
    };

    speech.say_with(message, &told)
}

/// The message of a notice, one naming who it is from where it is from someone named.
fn by_or_not(news: &News, by: &'static str, not: &'static str) -> &'static str {
    match news.by_name.is_some() {
        true => by,
        false => not,
    }
}

/// The message of a notice of what could not be delivered, for what it was.
fn not_delivered(undelivered: &Undelivered) -> &'static str {
    match undelivered {
        Undelivered::SharedWithYou { .. } => "notice-not-delivered-shared",
        Undelivered::Invited(InvitedInto::Project { .. }) => "notice-not-delivered-invited-project",
        Undelivered::Invited(InvitedInto::Instance) => "notice-not-delivered-invited-instance",
    }
}
