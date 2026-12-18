use std::collections::{HashMap, HashSet};

use feedback_contract::{order, status};
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::blocks;
use crate::feedback::column;
use crate::feedback::column::Allowed;
use crate::feedback::followed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{About, Feedback, FeedbackId, Giver, ReadingCopyPlace};
use crate::feedback::service;
use crate::feedback::service::Asked;
use crate::feedback::thread;
use crate::icons;
use crate::icons::Icon;
use crate::moment;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::model::Book;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service as readings;
use crate::route;
use crate::scenes::model::SceneId;
use crate::speech;

/// Which pieces are asked for: the first page, as what is shown was asked for anew;
/// as many as are shown, as the feedback given changed meanwhile; or the next page after them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Paged {
    Afresh,
    Again,
    More,
}

/// How many pieces a page of the feedback view holds.
const A_PAGE: usize = 50;

/// What the feedback shown is about: anything, or one thing, a copy, a section with everything in it, or a scene.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Narrowed {
    Anything,
    ReadingCopy(ReadingCopyId),
    Section(SectionId),
    Scene(SceneId),
}

impl Narrowed {
    fn value(&self) -> String {
        match self {
            Self::Anything => String::new(),
            Self::ReadingCopy(copy) => format!("copy:{copy}"),
            Self::Section(section) => format!("section:{section}"),
            Self::Scene(scene) => format!("scene:{scene}"),
        }
    }

    fn read(value: &str) -> Self {
        match value.split_once(':') {
            Some(("copy", copy)) => Self::ReadingCopy(ReadingCopyId::from(copy.to_owned())),
            Some(("section", section)) => Self::Section(SectionId::from(section.to_owned())),
            Some(("scene", scene)) => Self::Scene(SceneId::from(scene.to_owned())),
            _ => Self::Anything,
        }
    }

    /// Which of the project's feedback is paged through: a section with the sections under it and every scene in them.
    fn asked(&self, project: &ProjectId, book: Option<&Book>) -> Asked {
        let in_project = Asked::in_project(project);
        match self {
            Self::Anything => in_project,
            Self::ReadingCopy(copy) => Asked {
                reading_copies: vec![copy.clone()],
                ..in_project
            },
            Self::Scene(scene) => Asked {
                scenes: vec![scene.clone()],
                ..in_project
            },
            Self::Section(section) => {
                let (scenes, sections) = held_in(section, book);
                Asked {
                    scenes,
                    sections,
                    ..in_project
                }
            }
        }
    }
}

/// A section, the sections under it, and every scene in them, as the book reads now.
fn held_in(section: &SectionId, book: Option<&Book>) -> (Vec<SceneId>, Vec<SectionId>) {
    let mut scenes = Vec::new();
    let mut sections = vec![section.clone()];
    let Some(book) = book else {
        return (scenes, sections);
    };
    let mut outlined = book
        .sections
        .iter()
        .skip_while(|outlined| &outlined.section != section);
    let Some(top) = outlined.next() else {
        return (scenes, sections);
    };
    scenes.extend(top.scenes.iter().cloned());
    for under in outlined.take_while(|outlined| outlined.depth > top.depth) {
        sections.push(under.section.clone());
        scenes.extend(under.scenes.iter().cloned());
    }

    (scenes, sections)
}

/// Which feedback the view shows: what is still to be worked through, what is done, or all of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Showing {
    Pending,
    Done,
    All,
}

impl Showing {
    /// Whether a piece is shown so: one marked done meanwhile goes from what is pending, and back.
    fn holds(self, piece: &Feedback) -> bool {
        match self {
            Self::Pending => !piece.done,
            Self::Done => piece.done,
            Self::All => true,
        }
    }

    fn status(self) -> Option<&'static str> {
        match self {
            Self::Pending => Some(status::PENDING),
            Self::Done => Some(status::DONE),
            Self::All => None,
        }
    }
}

/// The feedback view: every piece submitted in the project, in every copy, newest first unless asked,
/// what is pending unless asked, a page at a time; each with who gave it, when, in which copy and on what,
/// marked done there by whoever may write, and opened at its place in its copy.
pub fn feedback_view(project: String) -> impl IntoView {
    provide_context(thread::Threads::here());
    let id = route::project_id(&project);
    Mentionable::provided_for(&id, None);
    let showing = RwSignal::new(Showing::Pending);
    let newest_first = RwSignal::new(true);
    let narrowed = RwSignal::new(Narrowed::Anything);
    let by = RwSignal::new(None::<String>);
    let book = RwSignal::new(None::<Book>);
    let asked = {
        let id = id.clone();

        Signal::derive(move || Asked {
            given_by: by.get().into_iter().collect(),
            ..book.with(|book| narrowed.with(|narrowed| narrowed.asked(&id, book.as_ref())))
        })
    };
    let pieces = RwSignal::new(Vec::<Feedback>::new());
    let more = RwSignal::new(false);
    let loaded = RwSignal::new(false);
    let listed_at = StoredValue::new(moment::now());
    let given_since = RwSignal::new(HashSet::<FeedbackId>::new());
    let none_at_all = RwSignal::new(false);
    let paging = Action::new_local({
        let id = id.clone();

        move |paged: &Paged| {
            let id = id.clone();
            let going_on = *paged == Paged::More;
            let after = going_on
                .then(|| {
                    pieces.with_untracked(|pieces| pieces.last().map(|piece| piece.id.clone()))
                })
                .flatten();
            let limit = match paged {
                Paged::Again => pieces.with_untracked(Vec::len).max(A_PAGE),
                Paged::Afresh | Paged::More => A_PAGE,
            };
            let status = showing.get_untracked().status();
            let asked = asked.get_untracked();
            let order = if newest_first.get_untracked() {
                order::NEWEST
            } else {
                order::OLDEST
            };

            let listed = moment::now();

            async move {
                let Ok(found) =
                    service::page_in(&asked, status, order, after.as_ref(), limit).await
                else {
                    return;
                };
                let nothing_shown = !going_on && found.is_empty();
                let everything = Asked::in_project(&id);
                let none_given = nothing_shown
                    && ((status.is_none() && asked == everything)
                        || service::page_in(&everything, None, order, None, 1)
                            .await
                            .is_ok_and(|any| any.is_empty()));
                _ = none_at_all.try_set(none_given);
                _ = more.try_set(found.len() == limit);
                if !going_on {
                    listed_at.set_value(listed);
                    _ = given_since.try_set(HashSet::new());
                }
                _ = pieces.try_update(|pieces| {
                    if !going_on {
                        pieces.clear();
                    }
                    pieces.extend(found);
                });
                _ = loaded.try_set(true);
            }
        }
    });
    Effect::new(move |_| {
        showing.track();
        newest_first.track();
        narrowed.track();
        by.track();
        paging.dispatch(Paged::Afresh);
    });
    let followed = expect_context::<FollowedFeedback>();
    Effect::new(move |heard_before: Option<()>| {
        let heard = followed.heard();
        if heard_before.is_none() {
            return;
        }
        if heard.missed {
            paging.dispatch(Paged::Again);
            return;
        }
        let any_gone =
            pieces.with_untracked(|pieces| pieces.iter().any(|piece| heard.is_gone(&piece.id)));
        if any_gone {
            pieces.update(|pieces| pieces.retain(|piece| !heard.is_gone(&piece.id)));
        }
        let changed = heard.changed_on_the_work();
        if changed.is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            let Ok(found) = service::pieces(&changed).await else {
                return;
            };
            let listed_at = listed_at.get_value();
            let (shown, elsewhere): (Vec<_>, Vec<_>) = found.into_iter().partition(|piece| {
                pieces.with_untracked(|pieces| pieces.iter().any(|one| one.id == piece.id))
            });
            let newly_given = elsewhere
                .iter()
                .filter(|piece| !piece.done && piece.submitted_at.is_some_and(|at| at > listed_at))
                .map(|piece| piece.id.clone());
            _ = given_since.try_update(|given_since| given_since.extend(newly_given));
            let showing = showing.get_untracked();
            _ = pieces.try_update(|pieces| {
                followed::taken_in(pieces, &changed, shown, false);
                pieces.retain(|piece| showing.holds(piece));
            });
        });
    });
    let copies = copies_listed(&id);
    read_into(&id, book);
    let slug = project.clone();
    let allowed = Allowed::in_project(&project);
    let pending = LocalResource::new({
        move || {
            pieces.track();
            let asked = asked.get();

            async move {
                service::pending(&asked)
                    .await
                    .map(|pending| pending.total)
                    .unwrap_or(0)
            }
        }
    });
    let givers = LocalResource::new({
        let id = id.clone();

        move || {
            let id = id.clone();

            async move { service::givers_in(&id).await.unwrap_or_default() }
        }
    });
    let choice = move |shown: Showing, said: &'static str| {
        crate::button_group::group_button(
            Signal::derive(move || showing.get() == shown),
            move || showing.set(shown),
            move || match (shown, pending.get().filter(|count| *count > 0)) {
                (Showing::Pending, Some(count)) => format!("{} · {count}", speech::say(said)),
                _ => speech::say(said),
            },
            None,
        )
    };

    let any_listed = Memo::new(move |_| !pieces.with(Vec::is_empty));

    blocks::page_within(
        "feedback-view",
        speech::said("view-feedback"),
        None,
        (),
        (
            html::div().class("feedback-view-bar").child((
                html::div()
                    .class("showing")
                    .child(crate::button_group::button_group(
                        speech::said("feedback-showing"),
                        (
                            choice(Showing::Pending, "feedback-filter-pending"),
                            choice(Showing::Done, "feedback-filter-done"),
                            choice(Showing::All, "feedback-filter-all"),
                        ),
                    )),
                html::div().class("narrowing").child((
                    about_picker(narrowed, copies, book),
                    giver_picker(by, givers),
                    html::button()
                        .r#type("button")
                        .class("ordering")
                        .on(ev::click, move |_| {
                            newest_first.update(|newest| *newest = !*newest)
                        })
                        .child(move || {
                            speech::say(if newest_first.get() {
                                "feedback-newest-first"
                            } else {
                                "feedback-oldest-first"
                            })
                        }),
                )),
            )),
            move || {
                let nothing = loaded.get() && pieces.with(Vec::is_empty);

                nothing.then(|| none_here(showing.get(), none_at_all.get(), &project))
            },
            move || {
                let given = given_since.with(HashSet::len);

                (given > 0).then(|| {
                    let mut args = FluentArgs::new();
                    args.set("count", given);

                    html::button()
                        .r#type("button")
                        .class("given-since")
                        .on(ev::click, move |_| _ = paging.dispatch(Paged::Afresh))
                        .child(speech::say_with("feedback-given-since", &args))
                })
            },
            html::section()
                .class("card listed feedback-list")
                .class(("empty-list", move || !any_listed.get()))
                .child(For(ForProps::builder()
                    .each(move || pieces.get())
                    .key(Clone::clone)
                    .children(move |piece| {
                        a_piece(piece, pieces, showing, copies, book, allowed, slug.clone())
                    })
                    .build())),
            move || {
                more.get().then(|| {
                    html::button()
                        .r#type("button")
                        .class("show-more")
                        .disabled(move || paging.pending().get())
                        .on(ev::click, move |_| _ = paging.dispatch(Paged::More))
                        .child(speech::said("feedback-show-more"))
                })
            },
        ),
    )
}

/// The picker narrowing the feedback to what is about one thing: a copy, or a section or scene of the book as it reads now.
fn about_picker(
    narrowed: RwSignal<Narrowed>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
) -> impl IntoView {
    let option = move |value: Narrowed, said: String| {
        let chosen = value.clone();

        html::option()
            .value(value.value())
            .selected(move || narrowed.with(|narrowed| narrowed == &chosen))
            .child(said)
    };

    html::label().class("about-picker").child((
        html::span().child(speech::said("feedback-about")),
        html::select()
            .on(ev::change, move |event| {
                narrowed.set(Narrowed::read(&event_target_value(&event)))
            })
            .child((
                option(Narrowed::Anything, speech::say("feedback-about-anything")),
                move || {
                    let mut listed: Vec<ListedReadingCopy> = copies
                        .get()
                        .map(|copies| copies.into_values().collect())
                        .unwrap_or_default();
                    listed.sort_by(|one, other| one.name.cmp(&other.name));

                    (!listed.is_empty()).then(|| {
                        html::optgroup()
                            .label(speech::say("feedback-about-copies"))
                            .child(
                                listed
                                    .into_iter()
                                    .map(|copy| option(Narrowed::ReadingCopy(copy.id), copy.name))
                                    .collect::<Vec<_>>(),
                            )
                    })
                },
                move || {
                    book.with(|book| {
                        book.iter()
                            .flat_map(|book| &book.sections)
                            .map(|outlined| {
                                let title = if outlined.title.trim().is_empty() {
                                    speech::say("heading-untitled")
                                } else {
                                    outlined.title.clone()
                                };

                                html::optgroup().label(title).child((
                                    option(
                                        Narrowed::Section(outlined.section.clone()),
                                        speech::say("feedback-about-section"),
                                    ),
                                    outlined
                                        .scenes
                                        .iter()
                                        .enumerate()
                                        .map(|(at, scene)| {
                                            option(
                                                Narrowed::Scene(scene.clone()),
                                                speech::say_about(
                                                    "feedback-about-scene",
                                                    "number",
                                                    &(at + 1).to_string(),
                                                ),
                                            )
                                        })
                                        .collect::<Vec<_>>(),
                                ))
                            })
                            .collect::<Vec<_>>()
                    })
                },
            )),
    ))
}

/// The picker narrowing the feedback to what one giver gave: everyone, you, or each other who gave any.
fn giver_picker(by: RwSignal<Option<String>>, givers: LocalResource<Vec<Giver>>) -> impl IntoView {
    let option = move |value: Option<String>, said: String| {
        let chosen = value.clone();

        html::option()
            .value(value.unwrap_or_default())
            .selected(move || by.with(|by| by == &chosen))
            .child(said)
    };

    html::label().class("giver-picker").child((
        html::span().child(speech::said("feedback-by")),
        html::select()
            .on(ev::change, move |event| {
                let value = event_target_value(&event);
                by.set((!value.is_empty()).then_some(value));
            })
            .child((
                option(None, speech::say("feedback-by-everyone")),
                move || {
                    givers
                        .get()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|giver| {
                            let named = giver_named(&giver);
                            option(Some(giver.giver), named)
                        })
                        .collect::<Vec<_>>()
                },
            )),
    ))
}

/// A giver as the picker names them: you, a guest by the name they go by, marked as one, or by the name they signed up with;
/// one who has none any more deleted their account, and is a former member.
fn giver_named(giver: &Giver) -> String {
    if giver.by_you {
        return speech::say("feedback-you");
    }

    match (&giver.name, giver.a_guest) {
        (Some(name), true) => speech::say_about("feedback-giver-guest", "name", name),
        (Some(name), false) => name.clone(),
        (None, _) => speech::say("feedback-by-a-former-member"),
    }
}

/// What the view says when it shows nothing: none given at all yet, and how to get some; or nothing left to do; or nothing done yet.
fn none_here(showing: Showing, none_at_all: bool, project: &str) -> AnyView {
    if none_at_all {
        return html::div()
            .class("nothing-yet")
            .child((
                html::p().child(speech::said("feedback-none-yet")),
                html::a()
                    .href(route::reading(project))
                    .child(speech::said("feedback-to-reading")),
            ))
            .into_any();
    }

    match showing {
        Showing::Pending | Showing::All => html::p()
            .class("nothing-yet")
            .child(speech::said("feedback-none-not-done"))
            .into_any(),
        Showing::Done => html::p()
            .class("nothing-yet")
            .child(speech::said("feedback-none-done"))
            .into_any(),
    }
}

#[allow(clippy::too_many_arguments)]
fn a_piece(
    piece: Feedback,
    pieces: RwSignal<Vec<Feedback>>,
    showing: RwSignal<Showing>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
    allowed: Allowed,
    project: String,
) -> impl IntoView {
    let id: FeedbackId = piece.id.clone();
    let done = piece.done;
    let shown_done = RwSignal::new(done);
    let leaving = RwSignal::new(false);
    let marking_done = Action::new_local(move |marked_done: &bool| {
        let id = id.clone();
        let marked_done = *marked_done;
        shown_done.set(marked_done);

        async move {
            match service::mark_done(&id, marked_done).await {
                Ok(marked) => {
                    let goes = showing.get_untracked() != Showing::All;
                    if goes {
                        _ = set_timeout(
                            move || _ = leaving.try_set(true),
                            column::SETTLED_BEFORE_LEAVING,
                        );
                    }
                    _ = set_timeout(
                        move || {
                            _ = pieces.try_update(|pieces| {
                                if goes {
                                    pieces.retain(|piece| piece.id != id);
                                } else if let Some(held) =
                                    pieces.iter_mut().find(|piece| piece.id == id)
                                {
                                    *held = marked;
                                }
                            });
                        },
                        column::SETTLED_BEFORE_LEAVING + column::LEAVING_FOR,
                    );
                }
                Err(_) => shown_done.set(done),
            }
        }
    });
    let deleting = Action::new_local({
        let id = piece.id.clone();

        move |_: &()| {
            let id = id.clone();

            async move {
                if service::delete(&id).await.is_ok() {
                    _ = pieces.try_update(|held| held.retain(|piece| piece.id != id));
                }
            }
        }
    });
    let yours = piece.by_you;
    let asked = column::deleting_asked_of(&piece);
    let (about, said_on, opened) = told_of(&piece, &project, copies, book);

    let replies = thread::thread(
        piece.id.clone(),
        piece.replies,
        thread::ReadByGuests::of(&piece, false),
    );

    html::article()
        .class("note")
        .class(("leaving", move || leaving.get()))
        .child((
            html::div().class("meta").child((
                column::who_leading_to(&piece, route::feedback_piece(&project, &piece.id)),
                about,
            )),
            said_on,
            column::said(&piece.comment, piece.erased),
            html::div().class("note-foot").child((
                opened,
                column::piece_links(route::feedback_piece(&project, &piece.id), true),
                move || {
                    (yours || allowed.deleting.get()).then(|| {
                        column::deleting_given(&asked, "feedback-delete-comment", deleting)
                    })
                },
                column::done_mark(done, shown_done, marking_done, allowed.marking),
            )),
            replies,
        ))
}

/// The project's reading copies, by their ids, to tell which copy a piece was given in.
pub(crate) fn copies_listed(
    project: &ProjectId,
) -> LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>> {
    let project = project.clone();

    LocalResource::new(move || {
        let project = project.clone();

        async move {
            readings::copies(&project)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|copy| (copy.id.clone(), copy))
                .collect()
        }
    })
}

/// Reads the project's live book into what is held, to name the sections and scenes feedback is on.
pub(crate) fn read_into(project: &ProjectId, book: RwSignal<Option<Book>>) {
    let project = project.clone();
    leptos::task::spawn_local(async move {
        if let Ok(read) = readings::live_book(&project).await {
            _ = book.try_set(Some(read));
        }
    });
}

/// What a piece is about, told as every kind of subject tells it, so the view itself knows none of them:
/// the line naming the kind, the thing and where in it; what in it was said on, as a quote of the text; and where it opens.
pub(crate) fn told_of(
    piece: &Feedback,
    project: &str,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
) -> (AnyView, AnyView, AnyView) {
    match &piece.about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => {
            let copy = reading_copy.clone();
            let named = {
                let place = place.clone();

                move || named_in_the_book(&place, book)
            };
            let about = html::div()
                .class("about-line")
                .child((
                    html::span()
                        .class("kind")
                        .attr("role", "img")
                        .attr("aria-label", speech::said("feedback-kind-text"))
                        .attr("title", speech::said("feedback-kind-text"))
                        .child(icons::mark(Icon::Scene)),
                    html::b().child(named),
                    html::span().class("in").child(move || {
                        copies.get().and_then(|copies| {
                            copies.get(&copy).map(|listed| {
                                speech::say_about("feedback-in-copy", "copy", &listed.name)
                            })
                        })
                    }),
                ))
                .into_any();
            let said_on = match place {
                ReadingCopyPlace::Passage { quote, .. } => html::p()
                    .class("quote")
                    .attr("title", speech::say_about("feedback-quote", "quote", quote))
                    .child(speech::say_about(
                        "feedback-quote",
                        "quote",
                        &column::shortened(quote),
                    ))
                    .into_any(),
                ReadingCopyPlace::Scene(_) => html::p()
                    .class("on")
                    .child(speech::said("feedback-on-the-scene"))
                    .into_any(),
                ReadingCopyPlace::Section(_) => html::p()
                    .class("on")
                    .child(speech::said("feedback-on-the-section"))
                    .into_any(),
                ReadingCopyPlace::Whole => ().into_any(),
            };
            let opened = html::a()
                .class("open-in-copy")
                .href(format!(
                    "{}?feedback={}",
                    route::reading_copy(project, &reading_copy.to_string()),
                    piece.id
                ))
                .child(speech::said("feedback-open-in-copy"))
                .into_any();

            (about, said_on, opened)
        }
    }
}

/// The name of a place in the book, as it reads now: a section's title, the section a scene lies in, or the whole work.
fn named_in_the_book(place: &ReadingCopyPlace, book: RwSignal<Option<Book>>) -> String {
    let titled = |found: Option<String>| match found.filter(|title| !title.trim().is_empty()) {
        Some(title) => title,
        None => speech::say("heading-untitled"),
    };

    match place {
        ReadingCopyPlace::Whole => speech::say("feedback-whole-work"),
        ReadingCopyPlace::Section(section) => titled(book.with(|held| {
            held.iter()
                .flat_map(|held| &held.sections)
                .find(|outlined| &outlined.section == section)
                .map(|outlined| outlined.title.clone())
        })),
        ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. } => {
            titled(book.with(|held| {
                held.iter()
                    .flat_map(|held| &held.sections)
                    .find(|outlined| outlined.scenes.contains(scene))
                    .map(|outlined| outlined.title.clone())
            }))
        }
    }
}
