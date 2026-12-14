use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};
use time::format_description::well_known::Rfc3339;

use crate::blocking;
use crate::http::ApiError;
use crate::live::Subscription;
use crate::moment;
use crate::notifications::notice::{InvitedInto, News, Notice, Told, Undelivered};
use crate::notifications::service;
use crate::route;
use crate::speech;
use crate::speech::Speech;
use crate::working_copy;
use crate::working_copy::{Versioned, WorkingCopies};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Intent {
    Dismiss,
}

/// The account's notices, as the bell holds them.
/// It holds which notice's dismissing is being asked about, whether its project is then blocked
/// from inviting again, and what last failed.
#[derive(Clone, Copy)]
pub struct Noticed {
    open: WorkingCopies<String, News, Intent>,
    asking: RwSignal<Option<String>>,
    blocking: RwSignal<bool>,
    refused: RwSignal<Option<ApiError>>,
}

impl Noticed {
    pub fn following() -> Self {
        let refused = RwSignal::new(None);
        let open = WorkingCopies::new(
            move |id: String, on: News, intent: Intent| async move {
                match intent {
                    Intent::Dismiss => match service::dismiss(&id, on.version).await {
                        Ok(()) | Err(ApiError::NotFound(_)) => {}
                        Err(failed) => return Err(failed),
                    },
                }

                Ok(on)
            },
            move |id: String| async move {
                service::open()
                    .await?
                    .into_iter()
                    .find(|news| news.id == id)
                    .map(|news| held(news).1)
                    .ok_or(ApiError::NotFound("notice"))
            },
            move |failure| _ = refused.try_set(Some(failure)),
        );
        let listing = move || {
            let reading = open.read_all(
                || async { Ok(service::open().await?.into_iter().map(held).collect()) },
                None,
            );
            task::spawn_local(async move {
                _ = reading.await;
            });
        };
        listing();
        StoredValue::new_local(Subscription::start(
            "notifications",
            &[("mine", "true")],
            move |_| listing(),
            listing,
        ));

        Self {
            open,
            asking: RwSignal::new(None),
            blocking: RwSignal::new(false),
            refused,
        }
    }

    pub fn notices(self) -> Vec<Notice> {
        self.open.shown().into_iter().map(Notice::News).collect()
    }

    pub fn refused(self) -> Option<ApiError> {
        self.refused.get()
    }

    fn dismiss(self, notice: String) {
        self.refused.set(None);
        self.asking.set(None);
        let ending = self.open.ending(&notice, Intent::Dismiss);
        task::spawn_local(async move {
            ending.await;
        });
    }

    fn ask_about_dismissing(self, notice: String) {
        self.blocking.set(false);
        self.asking.set(Some(notice));
    }

    /// Dismisses the notice, blocking its project from inviting again first where that was ticked.
    fn dismiss_asked(self, notice: String, project: String) {
        if !self.blocking.get_untracked() {
            return self.dismiss(notice);
        }
        self.refused.set(None);
        self.asking.set(None);
        task::spawn_local(async move {
            match blocking::service::block_inviting_by(&project).await {
                Ok(()) => self.dismiss(notice),
                Err(failure) => _ = self.refused.try_set(Some(failure)),
            }
        });
    }

    fn dismissing(self, notice: &String) -> Option<&'static str> {
        self.open.unanswered_on(notice).then_some("true")
    }
}

impl Versioned for News {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<News> for Intent {
    fn lay_over(&self, _: &mut News) {}

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        (self == earlier).then(|| self.clone())
    }
}

fn held(news: News) -> (String, News) {
    (news.id.clone(), news)
}

/// A notice in the bell, with its Dismiss; one that leads somewhere is put away once it is followed,
/// and the bell closed with `leaving`.
/// Dismissing what a project shared asks first, in place, whether the project may invite again.
pub fn row(noticed: Noticed, news: News, leaving: impl Fn() + Clone + 'static) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let noted_at = news.noted_at;
    let id = StoredValue::new(news.id.clone());
    let shared_by = StoredValue::new(match &news.told {
        Told::SharedWithYou { project, .. } => Some(project.clone()),
        _ => None,
    });
    let asked = Memo::new(move |_| {
        id.with_value(|id| noticed.asking.with(|asking| asking.as_ref() == Some(id)))
    });
    let told = match &news.told {
        Told::RoleChanged { .. } => {
            let news = news.clone();
            html::p().child(move || said(speech, &news)).into_any()
        }
        Told::Mentioned {
            project,
            feedback,
            subject,
        } => linked(
            noticed,
            &news,
            subject.as_ref().map_or_else(
                || route::feedback_piece(project, feedback),
                |subject| route::shared_subject_at(subject.kind(), subject.id(), feedback),
            ),
            "notice-mentioned-comment",
            leaving,
        )
        .into_any(),
        Told::SharedWithYou { token, .. } => linked(
            noticed,
            &news,
            route::shared_link(token),
            "notice-shared-copy",
            leaving,
        )
        .into_any(),
        Told::NotDelivered {
            undelivered: Undelivered::SharedWithYou { project, copy },
            ..
        } => linked(
            noticed,
            &news,
            route::reading_copy(project, copy),
            "notice-not-delivered-shared-copy",
            leaving,
        )
        .into_any(),
        Told::NotDelivered {
            undelivered: Undelivered::Invited(InvitedInto::Project { project }),
            ..
        } => linked(
            noticed,
            &news,
            route::members_invited(project),
            "notice-not-delivered-invitations",
            leaving,
        )
        .into_any(),
        Told::NotDelivered {
            undelivered: Undelivered::Invited(InvitedInto::Instance),
            ..
        } => linked(
            noticed,
            &news,
            route::INSTANCE_INVITATIONS.to_owned(),
            "notice-not-delivered-invitations",
            leaving,
        )
        .into_any(),
    };

    html::li().class("news").child((
        html::div().class("told").child((
            told,
            html::time()
                .class("when")
                .attr("datetime", noted_at.format(&Rfc3339).unwrap_or_default())
                .child(moment::human_time(noted_at)),
            move || {
                asked.get().then(|| {
                    crate::notifications::noticed::asking_before_dismissing(noticed, id, shared_by)
                })
            },
        )),
        move || {
            (!asked.get()).then(|| {
                html::button()
                    .r#type("button")
                    .class("dismiss")
                    .attr("aria-label", speech::said("problem-dismiss"))
                    .attr("title", speech::said("problem-dismiss"))
                    .attr("aria-busy", move || {
                        id.with_value(|id| noticed.dismissing(id))
                    })
                    .on(ev::click, move |_| match shared_by.get_value() {
                        Some(_) => noticed.ask_about_dismissing(id.get_value()),
                        None => noticed.dismiss(id.get_value()),
                    })
                    .child(speech::said("problem-dismiss"))
            })
        },
    ))
}

/// What a notice of something shared shows in place of its Dismiss while dismissing is asked about:
/// whether the project may invite again, unticked, then dismissing or going back.
fn asking_before_dismissing(
    noticed: Noticed,
    id: StoredValue<String>,
    shared_by: StoredValue<Option<String>>,
) -> impl IntoView {
    html::div().class("declining").child((
        html::p()
            .class("asked")
            .child(speech::said("notice-shared-dismiss-asked")),
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || noticed.blocking.get())
                .on(ev::change, move |event| {
                    noticed.blocking.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("notice-block-project")),
        )),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    noticed.dismiss_asked(id.get_value(), shared_by.get_value().unwrap_or_default())
                })
                .child(speech::said("problem-dismiss")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| noticed.asking.set(None))
                .child(speech::said("notice-back")),
        )),
    ))
}

/// What a notice that leads somewhere says, its words naming where drawn as the link there,
/// which puts the notice away once followed.
fn linked(
    noticed: Noticed,
    news: &News,
    href: String,
    words: &'static str,
    leaving: impl Fn() + Clone + 'static,
) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let followed = news.id.clone();
    let part = |which: fn((String, String, String)) -> String| {
        let news = news.clone();
        move || which(said_around_the_link(speech, &news, words))
    };

    html::p().child((
        part(|(before, _, _)| before),
        html::a()
            .href(href)
            .on(ev::click, move |_| {
                noticed.dismiss(followed.clone());
                leaving();
            })
            .child(part(|(_, linked, _)| linked)),
        part(|(_, _, after)| after),
    ))
}

/// Stands where the words naming where a notice leads go, so they can be drawn as the link there.
const THE_LINK: &str = "\u{E000}";

/// What a notice says, in three: the words before those naming where it leads, those words, and the words after.
fn said_around_the_link(
    speech: Speech,
    news: &News,
    words: &'static str,
) -> (String, String, String) {
    let said = said(speech, news);
    let (before, after) = said.split_once(THE_LINK).unwrap_or((&said, ""));

    (before.to_owned(), speech.say(words), after.to_owned())
}

/// What a notice says, naming whoever and wherever it can.
fn said(speech: Speech, news: &News) -> String {
    let mut told = FluentArgs::new();
    told.set(
        "project",
        news.project_name
            .clone()
            .unwrap_or_else(|| speech.say("notice-unnamed-project")),
    );
    if let Some(by) = &news.by_name {
        told.set("by", by.clone());
    }
    told.set("comment", THE_LINK);
    told.set("copy", THE_LINK);
    told.set("invitations", THE_LINK);
    let message = match (&news.told, news.by_name.is_some()) {
        (Told::RoleChanged { role }, by) => {
            told.set("role", role.named());
            if by {
                "notice-role-changed-by"
            } else {
                "notice-role-changed"
            }
        }
        (Told::Mentioned { .. }, true) => "notice-mentioned-by",
        (Told::Mentioned { .. }, false) => "notice-mentioned",
        (Told::SharedWithYou { .. }, true) => "notice-shared-by",
        (Told::SharedWithYou { .. }, false) => "notice-shared",
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::SharedWithYou { .. },
            },
            _,
        ) => {
            told.set("to", to.clone());
            "notice-not-delivered-shared"
        }
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::Invited(InvitedInto::Project { .. }),
            },
            _,
        ) => {
            told.set("to", to.clone());
            "notice-not-delivered-invited-project"
        }
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::Invited(InvitedInto::Instance),
            },
            _,
        ) => {
            told.set("to", to.clone());
            "notice-not-delivered-invited-instance"
        }
    };

    speech.say_with(message, &told)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::members::listed::Role;
    use crate::working_copy::Intent as _;

    fn a_role_changed() -> News {
        held(News {
            id: "notice_1".to_owned(),
            version: 1,
            noted_at: datetime!(2026-10-30 09:00 UTC),
            project_name: Some("Shared".to_owned()),
            by_name: Some("Ada Lovelace".to_owned()),
            told: Told::RoleChanged { role: Role::Author },
        })
        .1
    }

    #[test]
    fn a_dismissal_on_its_way_changes_nothing_shown() {
        // given: a notice not yet dismissed
        let noted = a_role_changed();

        // when: its dismissal is laid over it
        let mut shown = noted.clone();
        Intent::Dismiss.lay_over(&mut shown);

        // then: it shows as it was
        assert_eq!(shown, noted);
    }
}
