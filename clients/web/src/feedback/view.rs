use std::collections::{HashMap, HashSet};

use feedback_contract::{order, status};
use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use time::OffsetDateTime;

use crate::blocks;
use crate::feedback::column;
use crate::feedback::column::Allowed;
use crate::feedback::followed;
use crate::feedback::followed::{FollowedFeedback, Heard};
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
    FeedbackView::in_project(project).view()
}

/// What the view is asked to show: what is pending or done, in which order, about what and by whom.
#[derive(Clone, Copy)]
struct Chosen {
    project: StoredValue<ProjectId>,
    showing: RwSignal<Showing>,
    newest_first: RwSignal<bool>,
    narrowed: RwSignal<Narrowed>,
    by: RwSignal<Option<String>>,
    /// The project's live book, which tells what a section holds and names the places feedback is on.
    book: RwSignal<Option<Book>>,
}

impl Chosen {
    fn in_project(project: ProjectId) -> Self {
        Self {
            project: StoredValue::new(project),
            showing: RwSignal::new(Showing::Pending),
            newest_first: RwSignal::new(true),
            narrowed: RwSignal::new(Narrowed::Anything),
            by: RwSignal::new(None),
            book: RwSignal::new(None),
        }
    }

    /// Which of the project's feedback is asked for, as chosen and as the book reads now.
    fn asked(self) -> Asked {
        let given_by = self.by.get().into_iter().collect();
        let narrowed = self.project.with_value(|project| {
            self.book.with(|book| {
                self.narrowed
                    .with(|narrowed| narrowed.asked(project, book.as_ref()))
            })
        });

        Asked {
            given_by,
            ..narrowed
        }
    }

    /// All the project's feedback, whatever is chosen.
    fn everything(self) -> Asked {
        self.project.with_value(Asked::in_project)
    }

    fn order(self) -> &'static str {
        match self.newest_first.get_untracked() {
            true => order::NEWEST,
            false => order::OLDEST,
        }
    }

    /// Follows what is chosen, so what is shown is asked for afresh once it changes.
    fn track(self) {
        self.showing.track();
        self.newest_first.track();
        self.narrowed.track();
        self.by.track();
    }
}

/// The pieces the view lists, a page at a time, and what it tells about them:
/// whether there are more, whether any were given at all, and which were given since they were listed.
#[derive(Clone, Copy)]
struct Listed {
    pieces: RwSignal<Vec<Feedback>>,
    more: RwSignal<bool>,
    loaded: RwSignal<bool>,
    listed_at: StoredValue<OffsetDateTime>,
    given_since: RwSignal<HashSet<FeedbackId>>,
    none_at_all: RwSignal<bool>,
}

impl Listed {
    fn new() -> Self {
        Self {
            pieces: RwSignal::new(Vec::new()),
            more: RwSignal::new(false),
            loaded: RwSignal::new(false),
            listed_at: StoredValue::new(moment::now()),
            given_since: RwSignal::new(HashSet::new()),
            none_at_all: RwSignal::new(false),
        }
    }

    /// Asks for the pieces chosen, as `paged` says, and takes them in once told.
    /// What is asked is read at once, when the page is asked for.
    fn page(self, chosen: Chosen, paged: Paged) -> impl Future<Output = ()> + use<> {
        let going_on = paged == Paged::More;
        let after = going_on
            .then(|| {
                self.pieces
                    .with_untracked(|pieces| pieces.last().map(|piece| piece.id.clone()))
            })
            .flatten();
        let limit = crate::feedback::view::asked_up_to(paged, self.pieces.with_untracked(Vec::len));
        let status = chosen.showing.get_untracked().status();
        let asked = untrack(|| chosen.asked());
        let everything = chosen.everything();
        let order = chosen.order();
        let listed = moment::now();

        async move {
            let Ok(found) = service::page_in(&asked, status, order, after.as_ref(), limit).await
            else {
                return;
            };
            let nothing_shown = !going_on && found.is_empty();
            let none_given = nothing_shown
                && ((status.is_none() && asked == everything)
                    || service::page_in(&everything, None, order, None, 1)
                        .await
                        .is_ok_and(|any| any.is_empty()));
            _ = self.none_at_all.try_set(none_given);
            _ = self.more.try_set(found.len() == limit);
            if !going_on {
                self.listed_at.set_value(listed);
                _ = self.given_since.try_set(HashSet::new());
            }
            _ = self.pieces.try_update(|pieces| {
                if !going_on {
                    pieces.clear();
                }
                pieces.extend(found);
            });
            _ = self.loaded.try_set(true);
        }
    }

    /// Drops the pieces heard to have gone.
    fn forget_gone(self, heard: &Heard) {
        let any_gone = self
            .pieces
            .with_untracked(|pieces| pieces.iter().any(|piece| heard.is_gone(&piece.id)));
        if any_gone {
            self.pieces
                .update(|pieces| pieces.retain(|piece| !heard.is_gone(&piece.id)));
        }
    }

    /// Asks for the pieces heard to have changed: those listed take their new form, or leave where no longer shown,
    /// and those given elsewhere since the list was read are counted.
    async fn take_in(self, changed: Vec<FeedbackId>, showing: RwSignal<Showing>) {
        let Ok(found) = service::pieces(&changed).await else {
            return;
        };
        let (shown, elsewhere): (Vec<_>, Vec<_>) = found.into_iter().partition(|piece| {
            self.pieces
                .with_untracked(|pieces| pieces.iter().any(|one| one.id == piece.id))
        });
        let newly_given =
            crate::feedback::view::given_since(&elsewhere, self.listed_at.get_value());
        _ = self
            .given_since
            .try_update(|given_since| given_since.extend(newly_given));
        let showing = showing.get_untracked();
        _ = self.pieces.try_update(|pieces| {
            followed::taken_in(pieces, &changed, shown, false);
            pieces.retain(|piece| showing.holds(piece));
        });
    }

    /// A piece marked done or not done: it leaves the list where it goes, else takes its new form.
    fn marked(self, marked: Feedback, goes: bool) {
        _ = self
            .pieces
            .try_update(|pieces| crate::feedback::view::marked_in(pieces, marked, goes));
    }

    fn deleted(self, piece: &FeedbackId) {
        _ = self
            .pieces
            .try_update(|held| held.retain(|held| held.id != *piece));
    }

    /// Whether the list was read and shows nothing.
    fn nothing(self) -> bool {
        self.loaded.get() && self.pieces.with(Vec::is_empty)
    }
}

/// The project's feedback as the view shows it: what is chosen, the pieces listed, and what is known around them,
/// the project's copies, its givers and how many pieces are pending.
/// Built once, it asks anew whenever the choice changes and follows what is heard about the work's feedback.
#[derive(Clone, Copy)]
struct FeedbackView {
    /// The project as the address names it, which the pages of the pieces lie under.
    slug: StoredValue<String>,
    chosen: Chosen,
    listed: Listed,
    paging: Action<Paged, ()>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    pending: LocalResource<u32>,
    givers: LocalResource<Vec<Giver>>,
    allowed: Allowed,
}

impl FeedbackView {
    fn in_project(project: String) -> Self {
        provide_context(thread::Threads::here());
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let chosen = Chosen::in_project(id.clone());
        let listed = Listed::new();
        let shown = Self {
            slug: StoredValue::new(project.clone()),
            chosen,
            listed,
            paging: Action::new_local(move |paged: &Paged| listed.page(chosen, *paged)),
            copies: crate::feedback::view::copies_listed(&id),
            pending: LocalResource::new(move || {
                listed.pieces.track();
                let asked = chosen.asked();

                async move {
                    service::pending(&asked)
                        .await
                        .map(|pending| pending.total)
                        .unwrap_or(0)
                }
            }),
            givers: LocalResource::new(move || {
                let id = chosen.project.get_value();

                async move { service::givers_in(&id).await.unwrap_or_default() }
            }),
            allowed: Allowed::in_project(&project),
        };
        shown.ask_afresh_once_chosen();
        shown.follow_what_is_heard();
        crate::feedback::view::read_into(&id, chosen.book);

        shown
    }

    fn ask(self, paged: Paged) {
        self.paging.dispatch(paged);
    }

    fn asking(self) -> bool {
        self.paging.pending().get()
    }

    fn ask_afresh_once_chosen(self) {
        Effect::new(move |_| {
            self.chosen.track();
            self.ask(Paged::Afresh);
        });
    }

    /// Takes in what is heard about the work's feedback: what went is dropped, what changed is asked for,
    /// and all that is shown is asked again whenever something was missed.
    fn follow_what_is_heard(self) {
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() {
                return;
            }
            if heard.missed {
                self.ask(Paged::Again);
                return;
            }
            self.listed.forget_gone(&heard);
            let changed = heard.changed_on_the_work();
            if changed.is_empty() {
                return;
            }
            leptos::task::spawn_local(self.listed.take_in(changed, self.chosen.showing));
        });
    }

    fn view(self) -> impl IntoView {
        let any_listed = Memo::new(move |_| !self.listed.pieces.with(Vec::is_empty));

        blocks::page_within(
            "feedback-view",
            speech::said("view-feedback"),
            None,
            (),
            (
                html::div()
                    .class("feedback-view-bar")
                    .child((self.showing(), self.narrowing())),
                move || self.listed.nothing().then(|| self.none_here()),
                move || self.given_since(),
                html::section()
                    .class("card listed feedback-list")
                    .class(("empty-list", move || !any_listed.get()))
                    .child(For(ForProps::builder()
                        .each(move || self.listed.pieces.get())
                        .key(Clone::clone)
                        .children(move |piece| ListedPiece::of(piece, self).view())
                        .build())),
                move || self.listed.more.get().then(|| self.show_more()),
            ),
        )
    }

    /// The choice of what is shown: what is pending, with how many are, what is done, or all of it.
    fn showing(self) -> impl IntoView {
        let showing = self.chosen.showing;
        let pending = self.pending;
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

        html::div()
            .class("showing")
            .child(crate::button_group::button_group(
                speech::said("feedback-showing"),
                (
                    choice(Showing::Pending, "feedback-filter-pending"),
                    choice(Showing::Done, "feedback-filter-done"),
                    choice(Showing::All, "feedback-filter-all"),
                ),
            ))
    }

    /// What narrows what is shown, to what it is about and who gave it, and the order it is shown in.
    fn narrowing(self) -> impl IntoView {
        let newest_first = self.chosen.newest_first;

        html::div().class("narrowing").child((
            about_picker(self.chosen.narrowed, self.copies, self.chosen.book),
            giver_picker(self.chosen.by, self.givers),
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
        ))
    }

    fn none_here(self) -> AnyView {
        let (showing, none_at_all) = (self.chosen.showing.get(), self.listed.none_at_all.get());

        self.slug
            .with_value(|project| none_here(showing, none_at_all, project))
    }

    /// How many pieces were given since the list was read, leading to it read afresh.
    fn given_since(self) -> Option<impl IntoView + use<>> {
        let given = self.listed.given_since.with(HashSet::len);

        (given > 0).then(|| {
            let mut args = FluentArgs::new();
            args.set("count", given);

            html::button()
                .r#type("button")
                .class("given-since")
                .on(ev::click, move |_| self.ask(Paged::Afresh))
                .child(speech::say_with("feedback-given-since", &args))
        })
    }

    fn show_more(self) -> impl IntoView {
        html::button()
            .r#type("button")
            .class("show-more")
            .disabled(move || self.asking())
            .on(ev::click, move |_| self.ask(Paged::More))
            .child(speech::said("feedback-show-more"))
    }
}

/// How many pieces are asked for: when asked again, as many as are shown and never fewer than a page; else a page.
fn asked_up_to(paged: Paged, shown: usize) -> usize {
    match paged {
        Paged::Again => shown.max(A_PAGE),
        Paged::Afresh | Paged::More => A_PAGE,
    }
}

/// The pieces given since the list was read, and not done, among some found elsewhere.
fn given_since(elsewhere: &[Feedback], listed_at: OffsetDateTime) -> Vec<FeedbackId> {
    elsewhere
        .iter()
        .filter(|piece| !piece.done && piece.submitted_at.is_some_and(|at| at > listed_at))
        .map(|piece| piece.id.clone())
        .collect()
}

/// A piece marked done or not done leaves the pieces where it goes, else takes the place of the one held.
fn marked_in(pieces: &mut Vec<Feedback>, marked: Feedback, goes: bool) {
    if goes {
        pieces.retain(|piece| piece.id != marked.id);
    } else if let Some(held) = pieces.iter_mut().find(|piece| piece.id == marked.id) {
        *held = marked;
    }
}

/// The picker narrowing the feedback to what is about one thing: a copy, or a section or scene of the book as it reads now.
fn about_picker(
    narrowed: RwSignal<Narrowed>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
) -> impl IntoView {
    html::label().class("about-picker").child((
        html::span().child(speech::said("feedback-about")),
        html::select()
            .on(ev::change, move |event| {
                narrowed.set(Narrowed::read(&event_target_value(&event)))
            })
            .child((
                about_option(
                    narrowed,
                    Narrowed::Anything,
                    speech::say("feedback-about-anything"),
                ),
                move || reading_copy_options(narrowed, copies),
                move || book.with(|book| book_options(narrowed, book.as_ref())),
            )),
    ))
}

/// One thing the feedback may be narrowed to, chosen while it is.
fn about_option(narrowed: RwSignal<Narrowed>, value: Narrowed, said: String) -> impl IntoView {
    html::option()
        .value(value.value())
        .selected(move || narrowed.with(|narrowed| narrowed == &value))
        .child(said)
}

/// The project's copies to narrow to, by their names; none while it has none.
fn reading_copy_options(
    narrowed: RwSignal<Narrowed>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
) -> Option<impl IntoView + use<>> {
    let listed = crate::feedback::view::by_name(copies.get().unwrap_or_default());

    (!listed.is_empty()).then(|| {
        html::optgroup()
            .label(speech::say("feedback-about-copies"))
            .child(
                listed
                    .into_iter()
                    .map(|reading_copy| {
                        about_option(
                            narrowed,
                            Narrowed::ReadingCopy(reading_copy.id),
                            reading_copy.name,
                        )
                    })
                    .collect::<Vec<_>>(),
            )
    })
}

/// The copies listed, sorted by their names.
fn by_name(copies: HashMap<ReadingCopyId, ListedReadingCopy>) -> Vec<ListedReadingCopy> {
    let mut listed: Vec<ListedReadingCopy> = copies.into_values().collect();
    listed.sort_by(|one, other| one.name.cmp(&other.name));

    listed
}

/// The sections of the book to narrow to, each with its scenes.
fn book_options(narrowed: RwSignal<Narrowed>, book: Option<&Book>) -> Vec<impl IntoView + use<>> {
    book.iter()
        .flat_map(|book| &book.sections)
        .map(|outlined| {
            let title = if outlined.title.trim().is_empty() {
                speech::say("heading-untitled")
            } else {
                outlined.title.clone()
            };

            html::optgroup().label(title).child((
                about_option(
                    narrowed,
                    Narrowed::Section(outlined.section.clone()),
                    speech::say("feedback-about-section"),
                ),
                outlined
                    .scenes
                    .iter()
                    .enumerate()
                    .map(|(at, scene)| {
                        about_option(
                            narrowed,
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
        .collect()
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

/// A piece listed in the feedback view, with who gave it, when, in which copy and on what;
/// marked done there by whoever may write, deleted by whoever wrote it or owns the project,
/// and leaving the list once marked where what is shown no longer holds it.
#[derive(Clone, Copy)]
struct ListedPiece {
    piece: StoredValue<Feedback>,
    shown_in: FeedbackView,
    marking_done: Action<bool, ()>,
    deleting: Action<(), ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
    /// Whether it is leaving the list, once marked done or not done, before it goes.
    leaving: RwSignal<bool>,
}

impl ListedPiece {
    fn of(piece: Feedback, shown_in: FeedbackView) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let leaving = RwSignal::new(false);
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());
        let listed = shown_in.listed;
        let showing = shown_in.chosen.showing;

        Self {
            piece,
            shown_in,
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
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
                                move || listed.marked(marked, goes),
                                column::SETTLED_BEFORE_LEAVING + column::LEAVING_FOR,
                            );
                        }
                        Err(_) => shown_done.set(done),
                    }
                }
            }),
            deleting: Action::new_local(move |_: &()| {
                let id = id();

                async move {
                    if service::delete(&id).await.is_ok() {
                        listed.deleted(&id);
                    }
                }
            }),
            shown_done,
            leaving,
        }
    }

    /// Its own page, under the project.
    fn page(self) -> String {
        self.shown_in.slug.with_value(|project| {
            self.piece
                .with_value(|piece| route::feedback_piece(project, &piece.id))
        })
    }

    fn view(self) -> impl IntoView {
        let (about, said_on, opened) = self.piece.with_value(|piece| {
            self.shown_in.slug.with_value(|project| {
                told_of(
                    piece,
                    project,
                    self.shown_in.copies,
                    self.shown_in.chosen.book,
                )
            })
        });

        self.piece.with_value(|piece| {
            html::article()
                .class("note")
                .class(("leaving", move || self.leaving.get()))
                .child((
                    html::div()
                        .class("meta")
                        .child((column::who_leading_to(piece, self.page()), about)),
                    said_on,
                    column::said(&piece.comment, piece.erased),
                    self.foot(opened),
                    thread::thread(
                        piece.id.clone(),
                        piece.replies,
                        thread::ReadByGuests::of(piece, false),
                    ),
                ))
        })
    }

    /// Under what it says: where it opens, what leads to its page, deleting it, and its mark done.
    fn foot(self, opened: AnyView) -> impl IntoView {
        let allowed = self.shown_in.allowed;
        let (yours, done, asked) = self
            .piece
            .with_value(|piece| (piece.by_you, piece.done, column::deleting_asked_of(piece)));

        html::div().class("note-foot").child((
            opened,
            column::piece_links(self.page(), true),
            move || {
                (yours || allowed.deleting.get()).then(|| {
                    column::deleting_given(&asked, "feedback-delete-comment", self.deleting)
                })
            },
            column::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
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
        } => (
            about_line(reading_copy.clone(), place.clone(), copies, book).into_any(),
            said_on(place),
            html::a()
                .class("open-in-copy")
                .href(format!(
                    "{}?feedback={}",
                    route::reading_copy(project, &reading_copy.to_string()),
                    piece.id
                ))
                .child(speech::said("feedback-open-in-copy"))
                .into_any(),
        ),
    }
}

/// The line naming what a piece in a copy is on: the kind, the place in the book as it reads now, and the copy.
fn about_line(
    reading_copy: ReadingCopyId,
    place: ReadingCopyPlace,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    book: RwSignal<Option<Book>>,
) -> impl IntoView {
    html::div().class("about-line").child((
        html::span()
            .class("kind")
            .attr("role", "img")
            .attr("aria-label", speech::said("feedback-kind-text"))
            .attr("title", speech::said("feedback-kind-text"))
            .child(icons::mark(Icon::Scene)),
        html::b().child(move || crate::feedback::view::named_in_the_book(&place, book)),
        html::span().class("in").child(move || {
            copies.get().and_then(|copies| {
                copies
                    .get(&reading_copy)
                    .map(|listed| speech::say_about("feedback-in-copy", "copy", &listed.name))
            })
        }),
    ))
}

/// What in a copy a piece was said on: a quote of its passage, the scene or the section; nothing for the whole.
fn said_on(place: &ReadingCopyPlace) -> AnyView {
    match place {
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

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::feedback::model::FeedbackKind;

    fn a_piece(id: &str) -> Feedback {
        Feedback {
            id: FeedbackId::from(id.to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from("reading-copy".to_owned()),
                place: ReadingCopyPlace::Whole,
            },
            kind: FeedbackKind::Comment,
            comment: Vec::new(),
            draft: false,
            by_you: false,
            written_by: None,
            by_a_guest: false,
            written_at: OffsetDateTime::UNIX_EPOCH,
            submitted_at: Some(OffsetDateTime::UNIX_EPOCH),
            edited: false,
            done: false,
            replies: 0,
            erased: false,
        }
    }

    fn named(pieces: &[Feedback]) -> Vec<String> {
        pieces.iter().map(|piece| piece.id.to_string()).collect()
    }

    #[test]
    fn asked_again_asks_for_as_many_as_are_shown_and_at_least_a_page() {
        // expect: asked again, as many as are shown, never fewer than a page
        assert_eq!(asked_up_to(Paged::Again, A_PAGE + 7), A_PAGE + 7);
        assert_eq!(asked_up_to(Paged::Again, 3), A_PAGE);

        // and: afresh or for more, one page
        assert_eq!(asked_up_to(Paged::Afresh, A_PAGE + 7), A_PAGE);
        assert_eq!(asked_up_to(Paged::More, A_PAGE + 7), A_PAGE);
    }

    #[test]
    fn only_pieces_given_since_the_list_was_read_and_not_done_are_counted() {
        // given: the list read at a moment, and pieces given before, after, done after and not given at all
        let listed_at = OffsetDateTime::UNIX_EPOCH + Duration::hours(1);
        let after = Some(listed_at + Duration::minutes(1));
        let elsewhere = [
            a_piece("before"),
            Feedback {
                submitted_at: after,
                ..a_piece("after")
            },
            Feedback {
                submitted_at: after,
                done: true,
                ..a_piece("done")
            },
            Feedback {
                submitted_at: None,
                ..a_piece("draft")
            },
        ];

        // when: what was given since is told
        let given = given_since(&elsewhere, listed_at);

        // then: only the piece given after and not done counts
        assert_eq!(given, [FeedbackId::from("after".to_owned())]);
    }

    #[test]
    fn a_piece_marked_leaves_where_it_goes_and_else_takes_its_new_form() {
        // given: two pieces listed
        let mut pieces = vec![a_piece("first"), a_piece("second")];

        // when: the first is marked done where it stays shown
        marked_in(
            &mut pieces,
            Feedback {
                done: true,
                ..a_piece("first")
            },
            false,
        );

        // then: it takes its new form where it stood
        assert_eq!(named(&pieces), ["first", "second"]);
        assert!(pieces[0].done);

        // when: the second is marked done where it goes
        marked_in(
            &mut pieces,
            Feedback {
                done: true,
                ..a_piece("second")
            },
            true,
        );

        // then: it leaves the list
        assert_eq!(named(&pieces), ["first"]);
    }

    #[test]
    fn a_narrowing_is_read_back_from_its_value() {
        // given: each kind of narrowing
        let narrowings = [
            Narrowed::Anything,
            Narrowed::ReadingCopy(ReadingCopyId::from("r".to_owned())),
            Narrowed::Section(SectionId::from("s".to_owned())),
            Narrowed::Scene(SceneId::from("c".to_owned())),
        ];

        // expect: each is read back as it was
        for narrowed in narrowings {
            assert_eq!(Narrowed::read(&narrowed.value()), narrowed);
        }
    }
}
