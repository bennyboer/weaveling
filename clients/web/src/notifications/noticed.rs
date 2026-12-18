use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};
use time::format_description::well_known::Rfc3339;

use crate::avatar;
use crate::blocking;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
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
/// It holds which notice's project is being asked about keeping from inviting again,
/// and what last failed.
#[derive(Clone, Copy)]
pub struct Noticed {
    open: WorkingCopies<String, News, Intent>,
    asking: RwSignal<Option<String>>,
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

    fn ask_about_blocking(self, notice: String) {
        self.asking.set(Some(notice));
    }

    /// Keeps the notice's project from inviting again, then dismisses the notice.
    fn block_and_dismiss(self, notice: String, project: String) {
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

/// A notice in the bell: who it is from, what it says with its names set apart, how long ago,
/// what it leads to, and its Dismiss; one that leads somewhere is put away once it is followed,
/// and the bell closed with `leaving`.
/// What a project shared also offers to keep the project from inviting again, asked in place.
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
    let lead = match (&news.told, &news.by, &news.by_name) {
        (Told::NotDelivered { .. }, _, _) => crate::notifications::noticed::marked("alarm"),
        (_, Some(by), Some(name)) => avatar::avatar(by, Some(name), None).into_any(),
        _ => crate::notifications::noticed::marked("quiet"),
    };
    let leads_to = crate::notifications::noticed::leads_to(&news.told);
    let said = {
        let news = news.clone();
        move || crate::notifications::noticed::emphasised(&said(speech, &news))
    };
    let followed = news.id.clone();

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
                    .on(ev::click, move |_| {
                        noticed.dismiss(followed.clone());
                        leaving();
                    })
                    .child(speech::said(words))
            }),
            move || {
                shared_by.with_value(Option::is_some).then(|| {
                    if asked.get() {
                        crate::notifications::noticed::asking_before_blocking(
                            noticed, id, shared_by,
                        )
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
                    .on(ev::click, move |_| noticed.dismiss(id.get_value()))
                    .child(icons::mark(Icon::Remove))
            })
        },
    ))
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
        Told::Replied { project, feedback } => Some((
            route::feedback_piece(project, feedback),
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
    let counted = |message: &'static str, count: u32| {
        let mut told = FluentArgs::new();
        told.set("count", count);

        speech.say_with(message, &told)
    };
    match (comments, remarks) {
        (_, 0) => counted("notice-feedback-given-comments", comments),
        (0, _) => counted("notice-feedback-given-remarks", remarks),
        _ => {
            let mut told = FluentArgs::new();
            told.set(
                "comments",
                counted("notice-feedback-given-comments", comments),
            );
            told.set("remarks", counted("notice-feedback-given-remarks", remarks));

            speech.say_with("notice-feedback-given-both", &told)
        }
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

/// Sets a name apart where a notice says it.
pub(super) fn named(name: &str) -> String {
    format!("{NAMED_FROM}{name}{NAMED_TO}")
}

const NAMED_FROM: char = '\u{E001}';
const NAMED_TO: char = '\u{E002}';

/// What a notice says, its names set apart.
pub(super) fn emphasised(said: &str) -> Vec<AnyView> {
    crate::notifications::noticed::pieces(said)
        .into_iter()
        .map(|(is_a_name, piece)| {
            if is_a_name {
                html::b().child(piece).into_any()
            } else {
                piece.into_any()
            }
        })
        .collect()
}

/// What a notice says, in pieces, each told whether it is a name.
fn pieces(said: &str) -> Vec<(bool, String)> {
    let mut pieces = Vec::new();
    let mut rest = said;
    while let Some((before, from)) = rest.split_once(NAMED_FROM) {
        let (name, after) = from.split_once(NAMED_TO).unwrap_or((from, ""));
        pieces.push((false, before.to_owned()));
        pieces.push((true, name.to_owned()));
        rest = after;
    }
    pieces.push((false, rest.to_owned()));
    pieces.retain(|(_, piece)| !piece.is_empty());

    pieces
}

/// What a notice of something shared asks in place of its Dismiss before keeping its project
/// from inviting again: doing so, which dismisses the notice too, or going back.
fn asking_before_blocking(
    noticed: Noticed,
    id: StoredValue<String>,
    shared_by: StoredValue<Option<String>>,
) -> impl IntoView {
    html::div().class("declining").child((
        html::p()
            .class("asked")
            .child(speech::said("notice-block-asked")),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    noticed.block_and_dismiss(
                        id.get_value(),
                        shared_by.get_value().unwrap_or_default(),
                    )
                })
                .child(speech::said("notice-block-confirm")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| noticed.asking.set(None))
                .child(speech::said("notice-back")),
        )),
    ))
}

/// What a notice says, naming whoever and wherever it can.
fn said(speech: Speech, news: &News) -> String {
    let mut told = FluentArgs::new();
    told.set(
        "project",
        news.project_name.as_deref().map_or_else(
            || speech.say("notice-unnamed-project"),
            crate::notifications::noticed::named,
        ),
    );
    if let Some(by) = &news.by_name {
        told.set("by", crate::notifications::noticed::named(by));
    }
    let shared = match &news.told {
        Told::NotDelivered { .. } => "notice-not-delivered-shared-copy",
        _ => "notice-shared-copy",
    };
    told.set("comment", speech.say("notice-mentioned-comment"));
    told.set("copy", speech.say(shared));
    told.set(
        "invitations",
        speech.say("notice-not-delivered-invitations"),
    );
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
        (Told::Replied { .. }, true) => "notice-replied-by",
        (Told::Replied { .. }, false) => "notice-replied",
        (Told::SharedWithYou { .. }, true) => "notice-shared-by",
        (Told::SharedWithYou { .. }, false) => "notice-shared",
        (
            Told::FeedbackGiven {
                comments, remarks, ..
            },
            by,
        ) => {
            told.set(
                "given",
                crate::notifications::noticed::given(speech, *comments, *remarks),
            );
            if by {
                "notice-feedback-given-by"
            } else {
                "notice-feedback-given"
            }
        }
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::SharedWithYou { .. },
            },
            _,
        ) => {
            told.set("to", crate::notifications::noticed::named(to));
            "notice-not-delivered-shared"
        }
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::Invited(InvitedInto::Project { .. }),
            },
            _,
        ) => {
            told.set("to", crate::notifications::noticed::named(to));
            "notice-not-delivered-invited-project"
        }
        (
            Told::NotDelivered {
                to,
                undelivered: Undelivered::Invited(InvitedInto::Instance),
            },
            _,
        ) => {
            told.set("to", crate::notifications::noticed::named(to));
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
            by: Some("account_ada".to_owned()),
            by_name: Some("Ada Lovelace".to_owned()),
            told: Told::RoleChanged { role: Role::Author },
        })
        .1
    }

    #[test]
    fn what_a_notice_says_is_cut_into_its_names_and_the_words_between() {
        // given: a notice naming who and where
        let said = format!(
            "{} made you an author of {}.",
            named("Ada"),
            named("The Loom")
        );

        // expect: the names apart from the words between them
        assert_eq!(
            pieces(&said),
            [
                (true, "Ada".to_owned()),
                (false, " made you an author of ".to_owned()),
                (true, "The Loom".to_owned()),
                (false, ".".to_owned()),
            ]
        );
    }

    #[test]
    fn a_notice_naming_nobody_is_one_piece() {
        // expect: words without a name are one piece, not a name
        assert_eq!(pieces("Nothing new."), [(false, "Nothing new.".to_owned())]);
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
