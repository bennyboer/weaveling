use std::collections::{HashMap, HashSet};

use leptos::html;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, view};
use leptos_router::hooks;

use crate::app::project_page;
use crate::members::model::Member;
use crate::members::roles::Roles;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::browser::{moment, route};
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shared::components::dialog;
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::shell::Inside;
use crate::speech;
use crate::speech::Speech;
use crate::trash::model::{Trashed, TrashedKind, Within};
use crate::trash::service;

/// The trash of one project as its page shows it: the scenes, ideas and comments in it, the members who may have deleted them,
/// the names of the reading copies comments were given on, which of them are being restored or deleted,
/// and the one asked to be deleted for good.
#[derive(Clone, Copy)]
struct ProjectTrash {
    project: Memo<String>,
    listed: RwSignal<Option<Vec<Trashed>>>,
    members: RwSignal<Vec<Member>>,
    copies: RwSignal<HashMap<ReadingCopyId, String>>,
    busy: RwSignal<HashSet<String>>,
    asked: RwSignal<Option<Trashed>>,
    refused: Refused,
}

impl ProjectTrash {
    fn of(project: Memo<String>) -> Self {
        let trash = Self {
            project,
            listed: RwSignal::new(None),
            members: RwSignal::new(Vec::new()),
            copies: RwSignal::new(HashMap::new()),
            busy: RwSignal::new(HashSet::new()),
            asked: RwSignal::new(None),
            refused: Refused::new(),
        };
        Effect::new(move || trash.list(trash.project.get()));

        trash
    }

    fn list(self, segment: String) {
        let project = route::project_id(&segment);
        task::spawn_local(async move {
            if let Ok(found) = crate::members::service::members_of(&project).await {
                _ = self.members.try_set(found.people);
            }
            if let Ok(found) = crate::readings::service::copies(&project).await {
                _ = self
                    .copies
                    .try_set(found.into_iter().map(|copy| (copy.id, copy.name)).collect());
            }
            match service::in_project(&project).await {
                Ok(found) => _ = self.listed.try_set(Some(found)),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    fn restore(self, trashed: Trashed) {
        self.settle(trashed, false);
    }

    fn delete_now(self, trashed: Trashed) {
        self.asked.set(None);
        self.settle(trashed, true);
    }

    /// Restores or deletes a thing for good; once that is done, it leaves the list.
    fn settle(self, trashed: Trashed, for_good: bool) {
        if !self
            .busy
            .try_update(|busy| busy.insert(trashed.id.clone()))
            .unwrap_or(false)
        {
            return;
        }
        task::spawn_local(async move {
            let settled = match for_good {
                true => service::delete_now(&trashed).await,
                false => service::restore(trashed.kind, &trashed.id).await,
            };
            _ = self.busy.try_update(|busy| busy.remove(&trashed.id));
            match settled {
                Ok(()) => {
                    _ = self.listed.try_update(|listed| {
                        if let Some(listed) = listed {
                            listed.retain(|held| held.id != trashed.id);
                        }
                    })
                }
                Err(failure) => self.refused.tell(failure),
            }
        });
    }
}

#[component]
pub fn ProjectTrashPage() -> impl IntoView {
    let params = hooks::use_params_map();
    let project = Memo::new(move |_| params.read().get("project").unwrap_or_default());

    move || project_page::unless_gone(&project.get(), move || trash_page(project))
}

fn trash_page(project: Memo<String>) -> impl IntoView {
    let trash = ProjectTrash::of(project);
    let may_change = Memo::new(move |_| expect_context::<Roles>().may_write(&project.get()));

    (
        move || shell::masthead(Some(Inside::of(&project.get(), None))),
        html::main().child(blocks::page_within(PageFrame {
            style_class: "trash-page",
            heading: speech::said("trash-heading"),
            lead: Some("project-trash-lead"),
            tabs: (),
            content: (
                trash.refused.shown(),
                blocks::card(
                    "listed",
                    (
                        move || placeholder(trash),
                        html::ul()
                            .class("projects trash")
                            .attr("aria-label", speech::said("trash-heading"))
                            .child(view! {
                                <For
                                    each=move || trash.listed.get().unwrap_or_default()
                                    key=|trashed| trashed.id.clone()
                                    let:trashed
                                >
                                    {trashed_row(trashed, trash, may_change)}
                                </For>
                            }),
                    ),
                ),
                move || {
                    trash
                        .asked
                        .get()
                        .map(|trashed| asking_for_good(trashed, trash))
                },
            ),
        })),
    )
}

fn placeholder(trash: ProjectTrash) -> Option<impl IntoView> {
    let message = match trash.listed.get() {
        None => "loading",
        Some(listed) if listed.is_empty() => "trash-empty",
        Some(_) => return None,
    };

    Some(html::p().class("empty").child(speech::said(message)))
}

fn shown_title(trashed: &Trashed) -> String {
    let given = crate::trash::model::title_given(trashed);
    match trashed.kind {
        TrashedKind::Comment => given.map_or_else(
            || speech::say("trashed-comment-untitled"),
            |said| format!("“{said}”"),
        ),
        TrashedKind::Scene | TrashedKind::Idea => {
            given.map_or_else(|| speech::say("untitled"), str::to_owned)
        }
    }
}

/// What else a thing in the trash was: where it lay, as a reply in a comment or in a reading copy,
/// how many things went with it, and whether only you see it.
fn told_beside(trashed: &Trashed, trash: ProjectTrash) -> impl IntoView + use<> {
    let speech = expect_context::<Speech>();
    let within = trashed.within.clone();
    let taken_along = trashed
        .kind
        .taken_along()
        .filter(|_| trashed.taken_along > 0)
        .map(|message| (message, trashed.taken_along));
    let told = move || {
        let mut told = Vec::new();
        match &within {
            Some(Within::Comment) => told.push(speech.say("trashed-within-comment")),
            Some(Within::ReadingCopy(copy)) => {
                if let Some(named) = trash.copies.with(|copies| copies.get(copy).cloned()) {
                    told.push(
                        speech.say_with("trashed-within-reading-copy", &[("copy", named.into())]),
                    );
                }
            }
            None => {}
        }
        if let Some((message, count)) = taken_along {
            told.push(speech.say_with(message, &[("count", count.into())]));
        }
        told.join(" · ")
    };

    html::span().class("told-beside").child((
        trashed.private.then(|| {
            html::span()
                .class("seen-mark only-me")
                .child(speech::said("trashed-private"))
        }),
        told,
    ))
}

fn trashed_row(trashed: Trashed, trash: ProjectTrash, may_change: Memo<bool>) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let kept_until = moment::human_time(trashed.until);
    let days_left = crate::trash::model::days_left(trashed.until, moment::now());
    let kind = trashed.kind.message();
    let deleter = trashed.clone();
    let told = move || {
        let named = trash
            .members
            .with(|members| crate::trash::model::deleter_named(&deleter, members));
        match named {
            Some(who) => format!(
                "{} · {} · ",
                speech.say(kind),
                speech.say_with("trashed-by", &[("who", who.into())]),
            ),
            None => format!("{} · ", speech.say(kind)),
        }
    };
    let ending = move || match days_left {
        Some(days) => speech.say_with("trash-gone-soon", &[("days", days.into())]),
        None => speech.say_with(
            "trash-kept-until",
            &[("moment", kept_until.as_str().into())],
        ),
    };
    let title = shown_title(&trashed);
    let beside = told_beside(&trashed, trash);
    let trashed = StoredValue::new(trashed);

    html::li().child((
        html::div().class("what").child((
            html::span().class("name").child(title),
            beside,
            html::span().class("stamp").child((
                told,
                html::span()
                    .class(("soon", days_left.is_some()))
                    .child(ending),
            )),
        )),
        row_actions(trashed, trash, may_change),
    ))
}

/// Restoring a thing in the trash, or deleting it now once asked, for whoever may change the project.
fn row_actions(
    trashed: StoredValue<Trashed>,
    trash: ProjectTrash,
    may_change: Memo<bool>,
) -> impl IntoView {
    let busy =
        move || trashed.with_value(|trashed| trash.busy.with(|busy| busy.contains(&trashed.id)));

    move || {
        may_change.get().then(|| {
            html::div().class("actions").child((
                html::button()
                    .r#type("button")
                    .class("danger")
                    .attr("disabled", busy)
                    .on(ev::click, move |_| {
                        trash.asked.set(Some(trashed.get_value()))
                    })
                    .child(speech::said("trash-delete-now")),
                html::button()
                    .r#type("button")
                    .attr("aria-busy", busy)
                    .on(ev::click, move |_| trash.restore(trashed.get_value()))
                    .child(speech::said("trash-restore")),
            ))
        })
    }
}

fn asking_for_good(trashed: Trashed, trash: ProjectTrash) -> impl IntoView {
    let told = speech::say_with(
        "asked-delete-now-told",
        &[(
            "title",
            crate::trash::model::title_given(&trashed)
                .map_or_else(|| shown_title(&trashed), str::to_owned)
                .into(),
        )],
    );
    let trashed = StoredValue::new(trashed);
    let cancel = move || trash.asked.set(None);

    dialog::modal(
        speech::say("asked-delete-now"),
        "",
        cancel,
        (
            html::p().child(told),
            html::div().class("dialog-actions").child((
                html::button()
                    .on(ev::click, move |_| cancel())
                    .child(speech::said("cancel")),
                html::button()
                    .class("danger")
                    .on(ev::click, move |_| trash.delete_now(trashed.get_value()))
                    .child(speech::said("answer-delete")),
            )),
        ),
    )
}
