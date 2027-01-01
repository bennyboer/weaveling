use leptos::prelude::*;
use leptos::{IntoView, html};
use live_contract::FrameDTO;
use readings_contract::WorkChangeDTO;

use crate::comments::column::Allowed;
use crate::comments::column::Commenting;
use crate::comments::column::CommentsColumn;
use crate::comments::column::ReadingCopyShown;
use crate::comments::marks as comments_marks;
use crate::comments::mentioning::Mentionable;
use crate::projects::model::ProjectId;
use crate::projects::open_project::OpenProject;
use crate::readings::comment_on_live;
use crate::readings::contents::Contents;
use crate::readings::copy_tools;
use crate::readings::left_off::Progress;
use crate::readings::model::{Applied, Work};
use crate::readings::passage::PassageOffer;
use crate::readings::reading_bar::{ReadingBar, WhatIsRead};
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service;
use crate::readings::way_through::WayThrough;
use crate::shared::browser::kept::Switch;
use crate::shared::browser::route;
use crate::shared::components::drawer;
use crate::shared::components::drawer::Drawer;
use crate::shared::components::text_set_up::SetUp;
use crate::shared::networking::asking::Asking;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem;
use crate::shared::networking::problem::Refused;
use crate::speech;

pub(crate) use crate::readings::work_text::safe_link;

/// Where whether the contents were left open is kept.
const CONTENTS_KEPT: &str = "weaveling.reading-contents";
/// Where how the text reads is kept on this device, for every work read here, the live one, a copy and the guest's view alike.
const SET_UP_KEPT: &str = "reading";
/// Where whether a copy's comments were left open is kept.
pub(crate) const COMMENTS_KEPT: &str = "weaveling.reading-comments";
/// Where the contents lie over the text, as on a phone, they start closed.
const LYING_OVER_THE_TEXT: &str = "(width <= 60rem)";
/// Where the contents and a copy's comments do not both fit beside the text, the comments starts closed.
const ROOM_FOR_BOTH: &str = "(width > 82.5rem)";

/// The work to read: the live work, or a reading copy of it.
/// Above the text, the switcher chooses between them.
pub fn reading_view(
    slug: String,
    copy: Option<String>,
    copy_gone: RwSignal<bool>,
) -> impl IntoView {
    ReadingView::in_project(slug, copy.map(ReadingCopyId::from), copy_gone).view()
}

/// The guest's view of the one reading copy they joined: its name above the text, the contents,
/// and their own comments on it, with nothing of the project around it.
pub fn guest_reading_view(copy: ReadingCopyId, copy_gone: RwSignal<bool>) -> impl IntoView {
    ReadingView::as_a_guest(copy, copy_gone).view()
}

/// The project a work is read in, and its reading copies to switch between.
#[derive(Clone, Copy)]
struct Project {
    slug: StoredValue<String>,
    copies: LocalResource<Vec<ListedReadingCopy>>,
}

/// A work as it is read: the live work or a reading copy of it, between the contents on the left
/// and, in a copy, its comments on the right.
/// Built once, it reads the copy, or follows the live work as it is written.
#[derive(Clone, Copy)]
struct ReadingView {
    /// The project around the work; none for a guest, who sees nothing of it.
    project: Option<Project>,
    /// The reading copy read; none on the live work.
    reading_copy: Option<StoredValue<ReadingCopyId>>,
    work: RwSignal<Option<Work>>,
    /// What failed in reading the work, shown in its place.
    failed: Refused,
    /// The reading copy read, as it is listed.
    chosen: RwSignal<Option<ListedReadingCopy>>,
    rail: Drawer,
    /// The drawer of a copy's comments.
    said: Drawer,
    commenting: Commenting,
    allowed: Allowed,
    set_up: SetUp,
    progress: Option<Progress>,
    /// Whether comments are marked in the text, switched below it; offered in a copy only.
    marks: Option<Switch>,
}

impl ReadingView {
    fn in_project(
        slug: String,
        reading_copy: Option<ReadingCopyId>,
        copy_gone: RwSignal<bool>,
    ) -> Self {
        let (rail, said) = crate::readings::view::drawers(reading_copy.is_some());
        let project = route::project_id(&slug);
        let work = RwSignal::new(None);
        let failed = Refused::new();
        let chosen = RwSignal::new(None);
        Mentionable::provided_for(&project, reading_copy.as_ref());
        match &reading_copy {
            None => crate::readings::view::follow_the_live_work(project.clone(), work, failed),
            Some(reading_copy) => CopyToRead {
                reading_copy: reading_copy.clone(),
                work,
                chosen,
                failed,
                gone: copy_gone,
            }
            .read(),
        }
        let project = StoredValue::new(project);
        let copies = LocalResource::new(move || {
            let project = project.get_value();

            async move { service::copies(&project).await.unwrap_or_default() }
        });
        let marks = reading_copy
            .is_some()
            .then(|| comments_marks::marks_shown(comments_marks::KEPT_WHILE_READING));
        let allowed = Allowed::in_project(&slug);
        let commenting = match &reading_copy {
            Some(reading_copy) => {
                Commenting::in_reading_copy(reading_copy.clone(), said, allowed.marking)
            }
            None => Commenting::on_the_live_work(allowed.marking),
        };

        Self {
            project: Some(Project {
                slug: StoredValue::new(slug),
                copies,
            }),
            reading_copy: reading_copy.clone().map(StoredValue::new),
            work,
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
        let work = RwSignal::new(None);
        let failed = Refused::new();
        let chosen = RwSignal::new(None);
        CopyToRead {
            reading_copy: reading_copy.clone(),
            work,
            chosen,
            failed,
            gone: copy_gone,
        }
        .read();
        let marks = comments_marks::marks_shown(comments_marks::KEPT_WHILE_READING);

        Self {
            project: None,
            reading_copy: Some(StoredValue::new(reading_copy.clone())),
            work,
            failed,
            chosen,
            rail,
            said,
            commenting: Commenting::in_reading_copy(
                reading_copy.clone(),
                said,
                Signal::stored(false),
            ),
            allowed: Allowed::as_a_guest(),
            set_up: SetUp::kept(SET_UP_KEPT),
            progress: Some(Progress::of(reading_copy)),
            marks: Some(marks),
        }
    }

    /// The work once it is read, or what failed in its place.
    fn view(self) -> impl IntoView {
        let has_work = Memo::new(move |_| self.work.with(Option::is_some));

        move || {
            if let Some(failure) = self.failed.failure() {
                Some(problem::problem(failure).into_any())
            } else if has_work.get() {
                Some(match self.project {
                    Some(project) => self.in_the_project(project).into_any(),
                    None => self.for_a_guest().into_any(),
                })
            } else {
                None
            }
        }
    }

    /// The work read in its project: the switcher above it, and on the live work the copy to make for comments begun.
    fn in_the_project(self, project: Project) -> impl IntoView {
        let bar = (
            ReadingBar::of(WhatIsRead {
                slug: project.slug.get_value(),
                reading_copy: self
                    .reading_copy
                    .map(|reading_copy| reading_copy.get_value()),
                copies: project.copies,
                chosen: self.chosen,
                set_up: self.set_up,
                progress: self.progress,
            })
            .view(),
            self.progress
                .map(|progress| WayThrough::of(progress).view()),
        );
        let comments = self.reading_copy.map(|reading_copy| {
            let nothing_said = ViewFn::from(move || {
                crate::readings::nothing_said_yet::nothing_said_yet(
                    project.slug.get_value(),
                    reading_copy.get_value(),
                    self.chosen,
                )
                .into_any()
            });

            self.comments(reading_copy, Some(nothing_said)).into_any()
        });
        let on_the_live_work = self
            .reading_copy
            .is_none()
            .then(|| comment_on_live::asked(project.slug.get_value(), self.commenting, self.work));

        (
            self.read(bar.into_any(), comments),
            on_the_live_work,
            self.marks.map(crate::readings::view::marks_switched),
        )
    }

    /// The one reading copy a guest joined: its name above the text, and their own comments on it.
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
                        crate::shared::components::text_set_up::set_up_button(self.set_up),
                        self.progress
                            .map(|progress| copy_tools::copy_tools(progress, None)),
                    )),
            )),
            self.progress
                .map(|progress| WayThrough::of(progress).view()),
        );
        let comments = self
            .reading_copy
            .map(|reading_copy| self.comments(reading_copy, None).into_any());

        (
            self.read(bar.into_any(), comments),
            self.marks.map(crate::readings::view::marks_switched),
        )
    }

    /// The copy's comments in its column; while nothing is said about it, the column shows what it is given for that.
    fn comments(
        self,
        reading_copy: StoredValue<ReadingCopyId>,
        nothing_said: Option<ViewFn>,
    ) -> impl IntoView {
        CommentsColumn::on_reading_copy(ReadingCopyShown {
            reading_copy: reading_copy.get_value(),
            commenting: self.commenting,
            drawer: self.said,
            work: self.work,
            allowed: self.allowed,
            project: self.project.map(|project| project.slug.get_value()),
        })
        .view(nothing_said)
    }

    /// The text between the contents on the left and, in a copy, its comments on the right.
    /// The language the work is written in: a copy's as it was when the copy was made,
    /// and the live work's as the project's details name it now.
    fn language(self, open_project: Option<OpenProject>) -> Option<String> {
        match open_project.filter(|_| self.reading_copy.is_none()) {
            Some(open_project) => open_project.language(),
            None => self
                .work
                .with(|held| held.as_ref().and_then(|work| work.language.clone())),
        }
    }

    fn read(self, bar: AnyView, comments: Option<AnyView>) -> impl IntoView {
        let title = Memo::new(move |_| {
            self.work
                .with(|held| held.as_ref().map(|held| held.title.clone()))
                .unwrap_or_default()
        });
        let toggled = comments.is_some().then_some((self.said, self.commenting));
        let open_project = use_context::<OpenProject>();

        (
            Contents::of(self.work, self.rail, self.commenting).view(),
            html::div()
                .class("reading-view")
                .attr("data-text-size", move || self.set_up.text_size())
                .attr("data-font", move || self.set_up.font())
                .attr("data-line-width", move || self.set_up.line_width())
                .attr("data-line-spacing", move || self.set_up.line_spacing())
                .child((
                    bar,
                    html::article()
                        .class("work")
                        .attr("lang", move || self.language(open_project))
                        .child((
                            html::h1().child(move || title.get()),
                            crate::readings::work_text::parts(self.work, self.commenting),
                            PassageOffer::in_the_text(self.commenting).view(),
                        )),
                )),
            comments,
            crate::readings::drawer_toggles::toggles(self.rail, toggled),
        )
    }
}

/// The drawers of the contents and of a copy's comments, each opening as it was last left;
/// in a copy they are kept apart, where both do not fit beside the text.
fn drawers(in_a_copy: bool) -> (Drawer, Drawer) {
    let rail = Drawer::as_last_left(CONTENTS_KEPT, !crate::readings::view::lying_over_the_text());
    let said = Drawer::as_last_left(COMMENTS_KEPT, crate::readings::view::room_for_both());
    if in_a_copy {
        drawer::keep_apart(rail, said);
    }

    (rail, said)
}

/// Follows the live work as it is written: each change told swaps in the piece that changed.
fn follow_the_live_work(project: ProjectId, work: RwSignal<Option<Work>>, failed: Refused) {
    let asking = Asking::new();
    let reading_now = StoredValue::new(false);
    let followed = StoredValue::new(project.clone());
    let reading = Action::new_local(move |(): &()| {
        let project = followed.get_value();
        let asked = asking.next();
        reading_now.set_value(true);

        async move {
            let read = service::live_work(&project).await;
            if asking.is_latest(asked) {
                reading_now.set_value(false);
                match read {
                    Ok(read) => {
                        failed.clear();
                        work.update(|held| {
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
        let Ok(change) = serde_json::from_value::<WorkChangeDTO>(told.event) else {
            return;
        };
        let applied = work
            .try_update(|held| {
                held.as_mut()
                    .map(|held| held.apply(crate::readings::model::to_change(change)))
            })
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

/// A reading copy to read, and where what is read of it goes: the work, the copy as it is listed,
/// what failed, and whether the copy is gone.
struct CopyToRead {
    reading_copy: ReadingCopyId,
    work: RwSignal<Option<Work>>,
    chosen: RwSignal<Option<ListedReadingCopy>>,
    failed: Refused,
    gone: RwSignal<bool>,
}

impl CopyToRead {
    /// Reads the copy once, as it never changes; a copy not there is told apart, so the page can say so as a whole.
    fn read(self) {
        leptos::task::spawn_local(async move {
            match service::reading_copy(&self.reading_copy).await {
                Ok((listed, read)) => {
                    _ = self.chosen.try_set(Some(listed));
                    _ = self.work.try_set(Some(read));
                }
                Err(ApiError::NotFound(_)) => _ = self.gone.try_set(true),
                Err(failure) => self.failed.tell(failure),
            }
        });
    }
}

/// The switch in the status bar that marks comments in the text or not, among the tools at its left.
fn marks_switched(marks: Switch) -> impl IntoView {
    html::div().class("status-note").child(
        html::div()
            .class("tools")
            .child(comments_marks::marks_switch(marks)),
    )
}

/// Whether the contents and a copy's comments both fit beside the text.
fn room_for_both() -> bool {
    window()
        .match_media(ROOM_FOR_BOTH)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

/// Whether the drawers lie over the text, as on a phone.
pub(crate) fn lying_over_the_text() -> bool {
    window()
        .match_media(LYING_OVER_THE_TEXT)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}
