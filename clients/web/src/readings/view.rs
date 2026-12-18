use std::collections::{HashMap, HashSet};

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use live_contract::FrameDTO;
use readings_contract::BookChangeDTO;
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::asking::Asking;
use crate::assets::service as assets;
use crate::drawer;
use crate::drawer::{Drawer, Edge, Inside};
use crate::feedback::column as feedback;
use crate::feedback::column::Allowed;
use crate::feedback::column::Commenting;
use crate::feedback::column::FeedbackColumn;
use crate::feedback::marks as feedback_marks;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{FeedbackKind, ReadingCopyPlace};
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::live::Subscription;
use crate::outline::model::SectionId;
use crate::problem;
use crate::problem::Refused;
use crate::projects::model::ProjectId;
use crate::readings::comment_on_live;
use crate::readings::copy_tools;
use crate::readings::left_off::{Progress, WayThrough};
use crate::readings::model::{
    Applied, Block, Book, Change, FigureSize, Marks, OutlinedSection, Run,
};
use crate::readings::passage::PassageOffer;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service;
use crate::readings::switcher;
use crate::route;
use crate::scene_break;
use crate::scenes::model::SceneId;
use crate::speech;
use crate::text_set_up::SetUp;

const FIGURE_WIDTH: u32 = 1536;
const CONTENTS: &str = "reading-contents";
/// Where whether the contents were left open is kept.
const CONTENTS_KEPT: &str = "weaveling.reading-contents";
/// Where how the text reads is kept on this device, for every work read here, the live one, a copy and the guest's view alike.
const SET_UP_KEPT: &str = "reading";
/// Where whether a copy's feedback was left open is kept.
pub(crate) const FEEDBACK_KEPT: &str = "weaveling.reading-feedback";
/// Where the contents lie over the text, as on a phone, they start closed.
const LYING_OVER_THE_TEXT: &str = "(width <= 60rem)";
/// Where the contents and a copy's feedback do not both fit beside the text, the feedback starts closed.
const ROOM_FOR_BOTH: &str = "(width > 82.5rem)";

/// What the book shows, in reading order: each section, and each scene with something written.
/// A scene after another scene stands behind a scene break.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Shown {
    Section {
        section: SectionId,
        depth: u8,
        title: String,
    },
    Scene {
        scene: SceneId,
        after_a_scene: bool,
    },
}

/// The work to read: the live book, or a reading copy of it.
/// Above the text, the switcher chooses between them.
pub fn reading_view(
    slug: String,
    copy: Option<String>,
    copy_gone: RwSignal<bool>,
) -> impl IntoView {
    ReadingView::in_project(slug, copy.map(ReadingCopyId::from), copy_gone).view()
}

/// The guest's view of the one reading copy they joined: its name above the text, the contents,
/// and their own feedback on it, with nothing of the project around it.
pub fn guest_reading_view(copy: String, copy_gone: RwSignal<bool>) -> impl IntoView {
    ReadingView::as_a_guest(ReadingCopyId::from(copy), copy_gone).view()
}

/// The project a work is read in, and its reading copies to switch between.
#[derive(Clone, Copy)]
struct Project {
    slug: StoredValue<String>,
    copies: LocalResource<Vec<ListedReadingCopy>>,
}

/// A work as it is read: the live book or a reading copy of it, between the contents on the left
/// and, in a copy, its feedback on the right.
/// Built once, it reads the copy, or follows the live work as it is written.
#[derive(Clone, Copy)]
struct ReadingView {
    /// The project around the work; none for a guest, who sees nothing of it.
    project: Option<Project>,
    /// The reading copy read; none on the live work.
    reading_copy: Option<StoredValue<ReadingCopyId>>,
    book: RwSignal<Option<Book>>,
    /// What failed in reading the work, shown in its place.
    failed: Refused,
    /// The reading copy read, as it is listed.
    chosen: RwSignal<Option<ListedReadingCopy>>,
    rail: Drawer,
    /// The drawer of a copy's feedback.
    said: Drawer,
    commenting: Commenting,
    allowed: Allowed,
    set_up: SetUp,
    progress: Option<Progress>,
    /// Whether feedback is marked in the text, switched below it; offered in a copy only.
    marks: Option<RwSignal<bool>>,
}

impl ReadingView {
    fn in_project(
        slug: String,
        reading_copy: Option<ReadingCopyId>,
        copy_gone: RwSignal<bool>,
    ) -> Self {
        let (rail, said) = crate::readings::view::drawers(reading_copy.is_some());
        let project = route::project_id(&slug);
        let book = RwSignal::new(None);
        let failed = Refused::new();
        let chosen = RwSignal::new(None);
        Mentionable::provided_for(&project, reading_copy.as_ref());
        match &reading_copy {
            None => crate::readings::view::follow_the_live_work(project.clone(), book, failed),
            Some(reading_copy) => crate::readings::view::read_the_copy(
                reading_copy.clone(),
                book,
                chosen,
                failed,
                copy_gone,
            ),
        }
        let project = StoredValue::new(project);
        let copies = LocalResource::new(move || {
            let project = project.get_value();

            async move { service::copies(&project).await.unwrap_or_default() }
        });
        let marks = reading_copy
            .is_some()
            .then(|| feedback_marks::marks_shown(feedback_marks::KEPT_WHILE_READING));
        let allowed = Allowed::in_project(&slug);
        let commenting = match &reading_copy {
            Some(reading_copy) => Commenting::in_copy(reading_copy.clone(), said, allowed.marking),
            None => Commenting::on_the_live_work(allowed.marking),
        };

        Self {
            project: Some(Project {
                slug: StoredValue::new(slug),
                copies,
            }),
            reading_copy: reading_copy.clone().map(StoredValue::new),
            book,
            failed,
            chosen,
            rail,
            said,
            commenting,
            allowed,
            set_up: SetUp::kept(SET_UP_KEPT),
            progress: reading_copy.map(Progress::of),
            marks,
        }
    }

    fn as_a_guest(reading_copy: ReadingCopyId, copy_gone: RwSignal<bool>) -> Self {
        let (rail, said) = crate::readings::view::drawers(true);
        let book = RwSignal::new(None);
        let failed = Refused::new();
        let chosen = RwSignal::new(None);
        crate::readings::view::read_the_copy(reading_copy.clone(), book, chosen, failed, copy_gone);
        let marks = feedback_marks::marks_shown(feedback_marks::KEPT_WHILE_READING);

        Self {
            project: None,
            reading_copy: Some(StoredValue::new(reading_copy.clone())),
            book,
            failed,
            chosen,
            rail,
            said,
            commenting: Commenting::in_copy(reading_copy.clone(), said, Signal::stored(false)),
            allowed: Allowed::as_a_guest(),
            set_up: SetUp::kept(SET_UP_KEPT),
            progress: Some(Progress::of(reading_copy)),
            marks: Some(marks),
        }
    }

    /// The work once it is read, or what failed in its place.
    fn view(self) -> impl IntoView {
        let has_book = Memo::new(move |_| self.book.with(Option::is_some));

        move || {
            if let Some(failure) = self.failed.failure() {
                Some(problem::problem(failure).into_any())
            } else if has_book.get() {
                Some(match self.project {
                    Some(project) => self.in_the_project(project).into_any(),
                    None => self.for_a_guest().into_any(),
                })
            } else {
                None
            }
        }
    }

    /// The work read in its project: the switcher above it, and on the live work the copy to make for feedback begun.
    fn in_the_project(self, project: Project) -> impl IntoView {
        let bar = (
            switcher::reading_bar(
                project.slug.get_value(),
                self.reading_copy
                    .map(|reading_copy| reading_copy.get_value()),
                project.copies,
                self.chosen,
                self.set_up,
                self.progress,
            ),
            self.progress
                .map(|progress| WayThrough::of(progress).view()),
        );
        let feedback = self.reading_copy.map(|reading_copy| {
            let nothing_said = ViewFn::from(move || {
                copy_tools::nothing_said_yet(
                    project.slug.get_value(),
                    reading_copy.get_value(),
                    self.chosen,
                )
                .into_any()
            });

            self.feedback(reading_copy, Some(nothing_said)).into_any()
        });
        let on_the_live_work = self
            .reading_copy
            .is_none()
            .then(|| comment_on_live::asked(project.slug.get_value(), self.commenting, self.book));

        (
            self.read(bar.into_any(), feedback),
            on_the_live_work,
            self.marks.map(crate::readings::view::marks_switched),
        )
    }

    /// The one reading copy a guest joined: its name above the text, and their own feedback on it.
    fn for_a_guest(self) -> impl IntoView {
        let bar = (
            html::div().class("reading-bar").child((
                html::div()
                    .class("what-is-read")
                    .child(html::p().class("copy-name").child(move || {
                        self.chosen
                            .with(|held| held.as_ref().map(|copy| copy.name.clone()))
                    })),
                html::div()
                    .class("copy-bar")
                    .role("toolbar")
                    .attr("aria-label", speech::said("copy-bar"))
                    .child((
                        crate::text_set_up::set_up_button(self.set_up),
                        self.progress
                            .map(|progress| copy_tools::copy_tools(progress, None)),
                    )),
            )),
            self.progress
                .map(|progress| WayThrough::of(progress).view()),
        );
        let feedback = self
            .reading_copy
            .map(|reading_copy| self.feedback(reading_copy, None).into_any());

        (
            self.read(bar.into_any(), feedback),
            self.marks.map(crate::readings::view::marks_switched),
        )
    }

    /// The copy's feedback in its column; while nothing is said about it, the column shows what it is given for that.
    fn feedback(
        self,
        reading_copy: StoredValue<ReadingCopyId>,
        nothing_said: Option<ViewFn>,
    ) -> impl IntoView {
        FeedbackColumn::on_reading_copy(
            reading_copy.get_value(),
            self.commenting,
            self.said,
            self.book,
            self.allowed,
            self.project.map(|project| project.slug.get_value()),
        )
        .view(nothing_said)
    }

    /// The text between the contents on the left and, in a copy, its feedback on the right.
    fn read(self, bar: AnyView, feedback: Option<AnyView>) -> impl IntoView {
        let title = Memo::new(move |_| {
            self.book
                .with(|held| held.as_ref().map(|held| held.title.clone()))
                .unwrap_or_default()
        });
        let toggled = feedback.is_some().then_some((self.said, self.commenting));

        (
            Contents::of(self.book, self.rail, self.commenting).view(),
            html::div()
                .class("reading-view")
                .attr("data-text-size", move || self.set_up.text_size())
                .attr("data-font", move || self.set_up.font())
                .attr("data-line-width", move || self.set_up.line_width())
                .attr("data-line-spacing", move || self.set_up.line_spacing())
                .child((
                    bar,
                    html::article().class("book").child((
                        html::h1().child(move || title.get()),
                        crate::readings::view::parts(self.book, self.commenting),
                        PassageOffer::in_the_text(self.commenting).view(),
                    )),
                )),
            feedback,
            crate::readings::view::toggles(self.rail, toggled),
        )
    }
}

/// The drawers of the contents and of a copy's feedback, each opening as it was last left;
/// in a copy they are kept apart, where both do not fit beside the text.
fn drawers(in_a_copy: bool) -> (Drawer, Drawer) {
    let rail = Drawer::as_last_left(CONTENTS_KEPT, !crate::readings::view::lying_over_the_text());
    let said = Drawer::as_last_left(FEEDBACK_KEPT, crate::readings::view::room_for_both());
    if in_a_copy {
        drawer::keep_apart(rail, said);
    }

    (rail, said)
}

/// Follows the live book as it is written: each change told swaps in the piece that changed.
fn follow_the_live_work(project: ProjectId, book: RwSignal<Option<Book>>, failed: Refused) {
    let asking = Asking::new();
    let reading_now = StoredValue::new(false);
    let followed = StoredValue::new(project.clone());
    let reading = Action::new_local(move |(): &()| {
        let project = followed.get_value();
        let asked = asking.next();
        reading_now.set_value(true);

        async move {
            let read = service::live_book(&project).await;
            if asking.is_latest(asked) {
                reading_now.set_value(false);
                match read {
                    Ok(read) => {
                        failed.clear();
                        book.update(|held| {
                            let read = match held.as_ref() {
                                Some(before) => read.keeping_unchanged(before),
                                None => read,
                            };
                            *held = Some(read);
                        });
                    }
                    Err(failure) => failed.tell(failure),
                }
            }
        }
    });
    let heard = move |told: FrameDTO| {
        let Ok(change) = serde_json::from_value::<BookChangeDTO>(told.event) else {
            return;
        };
        let applied = book
            .try_update(|held| held.as_mut().map(|held| held.apply(Change::from(change))))
            .flatten();
        if reading_now.get_value() || applied != Some(Applied::Whole) {
            reading.dispatch(());
        }
    };
    let opened = move || _ = reading.dispatch(());
    let following = StoredValue::new_local(Some(Subscription::start(
        "readings",
        &[("project", project.to_string().as_str())],
        heard,
        opened,
    )));
    on_cleanup(move || following.set_value(None));
}

/// Reads a reading copy once, as it never changes; a copy not there is told apart, so the page can say so as a whole.
fn read_the_copy(
    reading_copy: ReadingCopyId,
    book: RwSignal<Option<Book>>,
    chosen: RwSignal<Option<ListedReadingCopy>>,
    failed: Refused,
    gone: RwSignal<bool>,
) {
    leptos::task::spawn_local(async move {
        match service::reading_copy(&reading_copy).await {
            Ok((listed, read)) => {
                _ = chosen.try_set(Some(listed));
                _ = book.try_set(Some(read));
            }
            Err(ApiError::NotFound(_)) => _ = gone.try_set(true),
            Err(failure) => failed.tell(failure),
        }
    });
}

/// The switch below the text that marks feedback in it or not.
fn marks_switched(marks: RwSignal<bool>) -> impl IntoView {
    html::div()
        .class("status-note")
        .child(feedback_marks::marks_switch(marks))
}

/// Whether the contents and a copy's feedback both fit beside the text.
fn room_for_both() -> bool {
    window()
        .match_media(ROOM_FOR_BOTH)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

/// On a phone the contents, and a copy's feedback, open from the status bar, as no tab may lie over the text.
/// Where the drawers' edges hold no tab, as on a phone, the contents and a copy's feedback open from a bar above the text,
/// each named, and the feedback with how much of it is not done yet.
fn toggles(rail: Drawer, said: Option<(Drawer, Commenting)>) -> impl IntoView {
    html::div().class("drawer-toggles").child((
        crate::readings::view::toggle(rail, "contents", CONTENTS, Icon::Section, Signal::stored(0)),
        said.map(|(said, commenting)| {
            crate::readings::view::toggle(
                said,
                "feedback",
                feedback::FEEDBACK,
                Icon::Comment,
                Signal::derive(move || commenting.not_done()),
            )
        }),
    ))
}

fn toggle(
    drawer: Drawer,
    named: &'static str,
    controls: &'static str,
    icon: Icon,
    counted: Signal<usize>,
) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-label", speech::said(named))
        .attr("aria-controls", controls)
        .attr("aria-expanded", move || drawer.is_open().to_string())
        .on(ev::click, move |_| drawer.toggle())
        .child((
            icons::mark(icon),
            html::span().child(speech::said(named)),
            move || {
                let count = counted.get();

                (count > 0).then(|| {
                    html::span()
                        .class("count")
                        .attr("aria-hidden", "true")
                        .child(count.to_string())
                })
            },
        ))
}

/// A section in the contents: how deep it lies, its title, whether sections lie under it, and whether those are folded away;
/// in a copy, how many comments in it are not done yet, those under it too while it is folded.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Listed {
    section: SectionId,
    depth: u8,
    title: String,
    nests: bool,
    folded: bool,
    not_done: usize,
}

/// The contents, as in the writing view: the sections only, each folding away the sections under it,
/// and all of them folded or unfolded at once; in a copy, each counts the comments in it not done yet.
#[derive(Clone, Copy)]
struct Contents {
    rail: Drawer,
    folded: RwSignal<HashSet<SectionId>>,
    /// The sections that others lie under.
    nesting: Memo<HashSet<SectionId>>,
    listed: Memo<Vec<Listed>>,
}

impl Contents {
    fn of(book: RwSignal<Option<Book>>, rail: Drawer, commenting: Commenting) -> Self {
        let folded = RwSignal::new(HashSet::<SectionId>::new());
        let nesting = Memo::new(move |_| {
            book.with(|held| {
                held.as_ref()
                    .map(|held| crate::readings::view::nesting_in(&held.sections))
                    .unwrap_or_default()
            })
        });
        let not_done = Memo::new(move |_| {
            book.get()
                .map(|book| commenting.not_done_by_section(&book))
                .unwrap_or_default()
        });
        let listed = Memo::new(move |_| {
            let nesting = nesting.get();
            not_done.with(|not_done| {
                folded.with(|folded| {
                    book.with(|held| {
                        let sections = held.as_ref().map_or(&[][..], |held| &held.sections[..]);

                        crate::readings::view::listed_in(sections, &nesting, folded, not_done)
                    })
                })
            })
        });

        Self {
            rail,
            folded,
            nesting,
            listed,
        }
    }

    fn all_unfolded(self) -> bool {
        self.folded.with(HashSet::is_empty)
    }

    fn all_folded(self) -> bool {
        let nesting = self.nesting.get();
        self.folded
            .with(|folded| nesting.iter().all(|section| folded.contains(section)))
    }

    fn unfold_all(self) {
        self.folded.set(HashSet::new());
    }

    fn fold_all(self) {
        self.folded.set(self.nesting.get_untracked());
    }

    /// Folds away the sections under one, or unfolds them.
    fn turn(self, section: &SectionId) {
        self.folded.update(|folded| {
            if !folded.remove(section) {
                folded.insert(section.clone());
            }
        });
    }

    fn view(self) -> impl IntoView {
        drawer::drawer(
            self.rail,
            Edge::Left,
            || speech::say("contents"),
            Inside {
                id: CONTENTS,
                named: speech::said("contents").into(),
                called: "contents",
                head: self.head(),
                body: html::ol()
                    .class("rail-entries")
                    .child(For(ForProps::builder()
                        .each(move || self.listed.get())
                        .key(Clone::clone)
                        .children(move |listed| self.entry(listed))
                        .build())),
            },
        )
    }

    /// The name of the contents, and folding all sections or unfolding them.
    fn head(self) -> impl IntoView {
        (
            html::p().class("tally").child(speech::said("contents")),
            html::button()
                .r#type("button")
                .class("fold-all")
                .attr("aria-label", speech::said("contents-unfold-all"))
                .attr("title", speech::said("contents-unfold-all"))
                .disabled(move || self.all_unfolded())
                .on(ev::click, move |_| self.unfold_all())
                .child(icons::mark(Icon::UnfoldAll)),
            html::button()
                .r#type("button")
                .class("fold-all")
                .attr("aria-label", speech::said("contents-fold-all"))
                .attr("title", speech::said("contents-fold-all"))
                .disabled(move || self.all_folded())
                .on(ev::click, move |_| self.fold_all())
                .child(icons::mark(Icon::FoldAll)),
        )
    }

    fn entry(self, listed: Listed) -> impl IntoView {
        let shown = match listed.title.trim() {
            "" => speech::say("heading-untitled"),
            _ => listed.title.clone(),
        };
        let section = StoredValue::new(listed.section);

        html::li()
            .class("rail-section")
            .style(("--depth", listed.depth.to_string()))
            .child((
                listed
                    .nests
                    .then(|| self.fold_button(section, !listed.folded, &shown)),
                html::button()
                    .r#type("button")
                    .class("rail-entry")
                    .on(ev::click, move |_| {
                        section
                            .with_value(|section| crate::readings::view::go_to(section, self.rail));
                    })
                    .child((
                        html::span().class("title").child(shown),
                        crate::readings::view::not_done_count(listed.not_done),
                    )),
            ))
    }

    fn fold_button(
        self,
        section: StoredValue<SectionId>,
        unfolded: bool,
        shown: &str,
    ) -> impl IntoView + use<> {
        html::button()
            .r#type("button")
            .class("fold")
            .attr("aria-expanded", unfolded.to_string())
            .attr(
                "aria-label",
                if unfolded {
                    speech::say_about("outline-fold", "section", shown)
                } else {
                    speech::say_about("contents-unfold", "section", shown)
                },
            )
            .on(ev::click, move |_| {
                section.with_value(|section| self.turn(section));
            })
            .child(icons::mark(if unfolded {
                Icon::Open
            } else {
                Icon::Closed
            }))
    }
}

/// How many comments in a section are not done yet, where there are any.
fn not_done_count(not_done: usize) -> Option<impl IntoView> {
    (not_done > 0).then(|| {
        let mut args = FluentArgs::new();
        args.set("count", not_done);

        html::span()
            .class("not-done")
            .attr("aria-label", speech::say_with("contents-not-done", &args))
            .attr("title", speech::say_with("contents-not-done", &args))
            .child(not_done.to_string())
    })
}

/// The sections that others lie under: each followed by one deeper than itself.
fn nesting_in(sections: &[OutlinedSection]) -> HashSet<SectionId> {
    sections
        .windows(2)
        .filter(|pair| pair[1].depth > pair[0].depth)
        .map(|pair| pair[0].section.clone())
        .collect()
}

/// The sections the contents list: those under a folded section are left out,
/// and what they count not done is added to the folded section's own.
fn listed_in(
    sections: &[OutlinedSection],
    nesting: &HashSet<SectionId>,
    folded: &HashSet<SectionId>,
    not_done: &HashMap<SectionId, usize>,
) -> Vec<Listed> {
    let mut listed: Vec<Listed> = Vec::new();
    let mut folded_below: Option<u8> = None;
    for outlined in sections {
        let counted = not_done.get(&outlined.section).copied().unwrap_or(0);
        if folded_below.is_some_and(|depth| outlined.depth > depth) {
            if let Some(shut) = listed.last_mut() {
                shut.not_done += counted;
            }
            continue;
        }
        let nests = nesting.contains(&outlined.section);
        let shut = nests && folded.contains(&outlined.section);
        folded_below = shut.then_some(outlined.depth);
        listed.push(Listed {
            section: outlined.section.clone(),
            depth: outlined.depth,
            title: outlined.title.clone(),
            nests,
            folded: shut,
            not_done: counted,
        });
    }

    listed
}

/// Brings a section's heading to the top, and puts the contents away where they lie over the text.
fn go_to(section: &SectionId, rail: Drawer) {
    if let Some(heading) = document().get_element_by_id(&heading_id(section)) {
        let at_the_top = ScrollIntoViewOptions::new();
        at_the_top.set_block(ScrollLogicalPosition::Start);
        heading.scroll_into_view_with_scroll_into_view_options(&at_the_top);
    }
    if crate::readings::view::lying_over_the_text() {
        rail.close();
    }
}

pub(crate) fn heading_id(section: &SectionId) -> String {
    format!("section-{section}")
}

/// Whether the drawers lie over the text, as on a phone.
pub(crate) fn lying_over_the_text() -> bool {
    window()
        .match_media(LYING_OVER_THE_TEXT)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

fn shown(book: &Book) -> Vec<Shown> {
    let mut shown = Vec::new();
    for outlined in &book.sections {
        let mut after_a_scene = false;
        shown.push(Shown::Section {
            section: outlined.section.clone(),
            depth: outlined.depth,
            title: outlined.title.clone(),
        });
        for scene in &outlined.scenes {
            if book.text_of(scene).is_some() {
                shown.push(Shown::Scene {
                    scene: scene.clone(),
                    after_a_scene,
                });
                after_a_scene = true;
            }
        }
    }

    shown
}

/// The book's parts in reading order, each section and scene offering to be commented on.
fn parts(book: RwSignal<Option<Book>>, commenting: Commenting) -> impl IntoView {
    let shown = Memo::new(move |_| {
        book.with(|held| {
            held.as_ref()
                .map(crate::readings::view::shown)
                .unwrap_or_default()
        })
    });

    For(ForProps::builder()
        .each(move || shown.get())
        .key(Clone::clone)
        .children(move |part| match part {
            Shown::Section {
                section,
                depth,
                title,
            } => crate::readings::view::section_part(&section, depth, title, commenting).into_any(),
            Shown::Scene {
                scene,
                after_a_scene,
            } => {
                crate::readings::view::scene_part(book, scene, after_a_scene, commenting).into_any()
            }
        })
        .build())
}

/// A section's heading, offering to comment on the section.
fn section_part(
    section: &SectionId,
    depth: u8,
    title: String,
    commenting: Commenting,
) -> impl IntoView + use<> {
    let named = speech::say_about("feedback-comment-on-section", "section", &title);

    html::div().class("section-head").child((
        crate::readings::view::section_heading(section, depth, title),
        CommentHere::on(ReadingCopyPlace::Section(section.clone()), commenting).view(named),
    ))
}

/// A scene's text, behind a scene break where it follows another scene, offering to comment on the scene.
fn scene_part(
    book: RwSignal<Option<Book>>,
    scene: SceneId,
    after_a_scene: bool,
    commenting: Commenting,
) -> impl IntoView {
    let marked = scene.to_string();
    let place = ReadingCopyPlace::Scene(scene.clone());
    let text =
        Memo::new(move |_| book.with(|held| held.as_ref().and_then(|held| held.text_of(&scene))));

    (
        after_a_scene.then(crate::readings::view::scene_break),
        html::section()
            .class("scene")
            .attr("data-scene", marked)
            .child((
                CommentHere::on(place, commenting)
                    .view(speech::say("feedback-comment-on-this-scene")),
                move || {
                    text.get()
                        .map(|told| crate::readings::view::blocks_of(told.blocks().to_vec(), &[]))
                },
            )),
    )
}

/// A quiet button beside a section or a scene that begins feedback on it, shown at all times and filled
/// while you have a draft about it, since such a draft is not marked in the text; then it leads to that draft instead.
/// Whoever may leave remarks chooses in a menu it opens between a comment and a remark, each marked where drafted;
/// anyone else begins a comment at once.
#[derive(Clone, Copy)]
struct CommentHere {
    place: StoredValue<ReadingCopyPlace>,
    commenting: Commenting,
    /// Whether the menu between a comment and a remark is open.
    choosing: RwSignal<bool>,
}

impl CommentHere {
    fn on(place: ReadingCopyPlace, commenting: Commenting) -> Self {
        let comment_here = Self {
            place: StoredValue::new(place),
            commenting,
            choosing: RwSignal::new(false),
        };
        comment_here.close_once_chosen_elsewhere();

        comment_here
    }

    fn close_once_chosen_elsewhere(self) {
        Effect::new(move |_| {
            if !self
                .place
                .with_value(|place| self.commenting.choosing_on(place))
            {
                self.choosing.set(false);
            }
        });
    }

    /// Whether you have a draft of a comment or a remark here.
    fn drafted(self) -> bool {
        self.place.with_value(|place| {
            self.commenting.drafted_on(place, FeedbackKind::Comment)
                || self.commenting.drafted_on(place, FeedbackKind::Remark)
        })
    }

    /// Whether you have a draft of a kind here.
    fn drafted_as(self, kind: FeedbackKind) -> bool {
        self.place
            .with_value(|place| self.commenting.drafted_on(place, kind))
    }

    /// Opens or closes the menu for whoever may leave remarks; anyone else begins a comment at once.
    fn pressed(self, event: &ev::MouseEvent) {
        if self.commenting.may_remark() {
            event.stop_propagation();
            let opening = !self.choosing.get_untracked();
            if opening {
                self.commenting.choose_on(self.place.get_value());
            }
            self.choosing.set(opening);
        } else {
            self.begin(FeedbackKind::Comment);
        }
    }

    fn begin(self, kind: FeedbackKind) {
        self.commenting.begin(self.place.get_value(), kind);
    }

    fn view(self, named: String) -> impl IntoView {
        (
            html::button()
                .r#type("button")
                .class("comment-here")
                .class(("drafted", move || self.drafted()))
                .attr("aria-label", named.clone())
                .attr("title", named)
                .attr("aria-haspopup", move || {
                    self.commenting.may_remark().then(|| "menu".to_owned())
                })
                .attr("aria-expanded", move || {
                    self.commenting
                        .may_remark()
                        .then(|| self.choosing.get().to_string())
                })
                .on(ev::click, move |event| self.pressed(&event))
                .child(icons::mark(Icon::Comment)),
            move || self.choosing.get().then(|| self.menu()),
        )
    }

    /// The menu the button opens for whoever may leave remarks: a comment or a remark on the place,
    /// each marked where you have a draft of it there.
    fn menu(self) -> impl IntoView {
        let menu: NodeRef<html::Div> = NodeRef::new();
        crate::readings::switcher::closed_when_clicked_away(menu, self.choosing);

        html::div()
            .class("comment-here-menu")
            .role("menu")
            .node_ref(menu)
            .child((
                self.choice(
                    FeedbackKind::Comment,
                    Icon::Comment,
                    "feedback-comment-on-passage",
                ),
                self.choice(
                    FeedbackKind::Remark,
                    Icon::Remark,
                    "feedback-remark-on-passage",
                ),
            ))
    }

    /// One kind of feedback in the menu.
    /// Once it is chosen the menu goes a frame later, as pointing at a draft begun again finishes on the next frame,
    /// and would not run once the menu it was begun from is gone.
    fn choice(self, kind: FeedbackKind, icon: Icon, named: &'static str) -> impl IntoView {
        html::button()
            .r#type("button")
            .role("menuitem")
            .class(("remark", kind == FeedbackKind::Remark))
            .class(("drafted", self.drafted_as(kind)))
            .on(ev::click, move |event| {
                event.stop_propagation();
                self.begin(kind);
                _ = request_animation_frame(move || _ = self.choosing.try_set(false));
            })
            .child((icons::mark(icon), html::span().child(speech::said(named))))
    }
}

fn section_heading(section: &SectionId, depth: u8, title: String) -> impl IntoView + use<> {
    let id = heading_id(section);

    match depth {
        0 => html::h2().id(id).child(title).into_any(),
        1 => html::h3().id(id).child(title).into_any(),
        _ => html::h4().id(id).child(title).into_any(),
    }
}

fn scene_break() -> impl IntoView {
    html::div()
        .class("scene-break")
        .role("separator")
        .child(scene_break::diamonds())
}

/// The blocks of a scene, or of a quote or a list item in it, each block that holds text marked with its path from the scene,
/// so a passage selected in it can say where it lies; a figure's text is its caption, marked so in its stead.
fn blocks_of(blocks: Vec<Block>, path: &[u32]) -> Vec<AnyView> {
    blocks
        .into_iter()
        .enumerate()
        .map(|(nth, held)| block(held, crate::readings::view::path_to(path, nth)))
        .collect()
}

/// The path of the nth block or item under a path.
fn path_to(path: &[u32], nth: usize) -> Vec<u32> {
    let mut at = path.to_vec();
    at.push(u32::try_from(nth).unwrap_or(u32::MAX));

    at
}

pub(crate) fn path_written(path: &[u32]) -> String {
    path.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn block(block: Block, path: Vec<u32>) -> AnyView {
    let written = path_written(&path);
    match block {
        Block::Paragraph(runs) => html::p()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        Block::Heading { level, runs } => {
            crate::readings::view::heading_block(level, runs, written)
        }
        Block::Quote(blocks) => html::blockquote()
            .child(blocks_of(blocks, &path))
            .into_any(),
        Block::List { ordered, items } => crate::readings::view::list_block(ordered, items, &path),
        Block::Code(text) => html::pre()
            .attr("data-block", written)
            .child(html::code().child(text))
            .into_any(),
        Block::Rule => scene_break().into_any(),
        Block::Figure {
            asset,
            size,
            caption,
        } => crate::readings::view::figure_block(&asset, size, caption, written),
    }
}

/// A heading inside a scene, below the headings of the sections.
fn heading_block(level: u8, runs: Vec<Run>, written: String) -> AnyView {
    match level {
        1 => html::h4()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        2 => html::h5()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        _ => html::h6()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
    }
}

fn list_block(ordered: bool, items: Vec<Vec<Block>>, path: &[u32]) -> AnyView {
    let items = items
        .into_iter()
        .enumerate()
        .map(|(nth, item)| {
            html::li().child(blocks_of(item, &crate::readings::view::path_to(path, nth)))
        })
        .collect::<Vec<_>>();

    if ordered {
        html::ol().child(items).into_any()
    } else {
        html::ul().child(items).into_any()
    }
}

fn figure_block(asset: &str, size: FigureSize, caption: String, written: String) -> AnyView {
    html::figure()
        .class(format!("figure {}", size.name()))
        .child((
            html::img()
                .src(assets::content(asset, FIGURE_WIDTH))
                .alt(caption.clone()),
            (!caption.is_empty()).then(|| {
                html::figcaption()
                    .attr("data-block", written)
                    .child(caption)
            }),
        ))
        .into_any()
}

fn runs_of(runs: Vec<Run>) -> Vec<AnyView> {
    runs.into_iter().map(run).collect()
}

fn run(run: Run) -> AnyView {
    match run {
        Run::Text { text, marks } => marked(text, marks),
        Run::Break => html::br().into_any(),
    }
}

fn marked(text: String, marks: Marks) -> AnyView {
    let mut shown = text.into_any();
    if marks.code {
        shown = html::code().child(shown).into_any();
    }
    if marks.emphasis {
        shown = html::em().child(shown).into_any();
    }
    if marks.strong {
        shown = html::strong().child(shown).into_any();
    }
    match marks.link.as_deref().filter(|link| safe_link(link)) {
        Some(link) => html::a()
            .href(link.to_owned())
            .target("_blank")
            .rel("noopener noreferrer")
            .child(shown)
            .into_any(),
        None => shown,
    }
}

pub(crate) fn safe_link(link: &str) -> bool {
    let lowered = link.to_ascii_lowercase();

    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lowered.starts_with(scheme) && lowered.len() > scheme.len())
        && !link.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_section(id: &str, depth: u8) -> OutlinedSection {
        OutlinedSection {
            section: SectionId::from(id.to_owned()),
            depth,
            title: id.to_uppercase(),
            scenes: Vec::new(),
        }
    }

    fn ids(ids: &[&str]) -> HashSet<SectionId> {
        ids.iter()
            .map(|id| SectionId::from((*id).to_owned()))
            .collect()
    }

    fn listed_as(listed: &[Listed]) -> Vec<(String, bool, bool, usize)> {
        listed
            .iter()
            .map(|listed| {
                (
                    listed.section.to_string(),
                    listed.nests,
                    listed.folded,
                    listed.not_done,
                )
            })
            .collect()
    }

    #[test]
    fn only_web_and_mail_links_are_followed() {
        // expect: web and mail addresses are links
        assert!(safe_link("https://example.org/loom"));
        assert!(safe_link("HTTP://example.org"));
        assert!(safe_link("mailto:ada@example.org"));
        // and: anything else, or a scheme alone, or one with spaces, is not
        assert!(!safe_link("javascript:alert(1)"));
        assert!(!safe_link("https://"));
        assert!(!safe_link("https://example.org/a b"));
        assert!(!safe_link("/projects/loom"));
    }

    #[test]
    fn a_section_nests_where_the_next_one_lies_deeper() {
        // given: a part with two chapters, the second with a scene section under it, and an epilogue
        let sections = [
            a_section("part", 0),
            a_section("one", 1),
            a_section("two", 1),
            a_section("inside", 2),
            a_section("epilogue", 0),
        ];

        // when: the sections that others lie under are found
        let nesting = nesting_in(&sections);

        // then: the part and the second chapter nest, and nothing else
        assert_eq!(nesting, ids(&["part", "two"]));
    }

    #[test]
    fn the_contents_list_every_section_while_nothing_is_folded() {
        // given: a part with a chapter under it, with two comments not done in the chapter
        let sections = [a_section("part", 0), a_section("one", 1)];
        let not_done = HashMap::from([(SectionId::from("one".to_owned()), 2)]);

        // when: the contents are listed with nothing folded
        let listed = listed_in(&sections, &ids(&["part"]), &HashSet::new(), &not_done);

        // then: both are listed, each with its own count
        assert_eq!(
            listed_as(&listed),
            vec![
                ("part".to_owned(), true, false, 0),
                ("one".to_owned(), false, false, 2),
            ]
        );
    }

    #[test]
    fn a_folded_section_hides_those_under_it_and_counts_what_they_leave_undone() {
        // given: a part with two chapters under it and an epilogue, comments not done in each
        let sections = [
            a_section("part", 0),
            a_section("one", 1),
            a_section("two", 1),
            a_section("epilogue", 0),
        ];
        let not_done = HashMap::from([
            (SectionId::from("part".to_owned()), 1),
            (SectionId::from("one".to_owned()), 2),
            (SectionId::from("two".to_owned()), 3),
            (SectionId::from("epilogue".to_owned()), 4),
        ]);

        // when: the contents are listed with the part folded
        let listed = listed_in(&sections, &ids(&["part"]), &ids(&["part"]), &not_done);

        // then: the chapters are left out, their counts added to the part's, and the epilogue follows
        assert_eq!(
            listed_as(&listed),
            vec![
                ("part".to_owned(), true, true, 6),
                ("epilogue".to_owned(), false, false, 4),
            ]
        );
    }

    #[test]
    fn a_section_folded_with_nothing_under_it_is_not_shown_folded() {
        // given: two chapters side by side, the first held as folded
        let sections = [a_section("one", 1), a_section("two", 1)];

        // when: the contents are listed
        let listed = listed_in(&sections, &HashSet::new(), &ids(&["one"]), &HashMap::new());

        // then: both are listed, neither folded
        assert_eq!(
            listed_as(&listed),
            vec![
                ("one".to_owned(), false, false, 0),
                ("two".to_owned(), false, false, 0),
            ]
        );
    }

    #[test]
    fn a_block_path_is_written_with_dots() {
        // given: the third block of the second item of a list, the first block of a scene
        let path = path_to(&path_to(&[0], 1), 2);

        // when: it is written
        let written = path_written(&path);

        // then: each step is told, parted by dots
        assert_eq!(written, "0.1.2");
    }
}
