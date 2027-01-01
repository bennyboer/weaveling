/// The note that tells the demo is not for real work, where the build is the demo.
mod demo_note;
/// The link to a project's members in the masthead.
mod members_link;
/// The masthead's ⋮ menu: the language, the theme and further ways.
pub mod more_menu;
/// Where in the work the page stands, shown in the masthead.
pub mod path;
/// How wide the status bar's own marks are, told to the page.
mod status_bar_marks;

use leptos::prelude::*;
use leptos::{IntoView, view};
use leptos::{ev, html};
use leptos_router::components::A;

use crate::accounts;
use crate::comments;
use crate::comments::followed::FollowedComments;
use crate::members::roles::Roles;
use crate::members::sharing;
use crate::notifications::bell;
use crate::projects::open_project::OpenProject;
use crate::projects::project_details;
use crate::rebuilds::chip::Rebuilds;
use crate::refusals::alarm::Alarm;
use crate::shared::browser::route;
use crate::shared::browser::theme;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shell::demo_note::DemoNote;
use crate::speech;
use crate::speech::picker;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Viewing {
    Board,
    Outline,
    Ideas,
    Comments,
    Write,
    Read,
}

impl Viewing {
    fn message(&self) -> &'static str {
        match self {
            Self::Board => "view-board",
            Self::Outline => "view-outline",
            Self::Ideas => "view-ideas",
            Self::Comments => "view-comments",
            Self::Write => "view-write",
            Self::Read => "view-read",
        }
    }

    fn at(&self, project: &str) -> String {
        match self {
            Self::Board => route::board(project),
            Self::Outline => route::outline(project),
            Self::Ideas => route::pool(project),
            Self::Comments => route::comments(project),
            Self::Write => route::writing(project),
            Self::Read => route::reading(project),
        }
    }
}

pub struct Inside {
    project: String,
    named: String,
    here: Option<Viewing>,
}

impl Inside {
    pub fn of(project: &str, here: Option<Viewing>) -> Self {
        Self {
            project: project.to_owned(),
            named: route::named(project),
            here,
        }
    }
}

pub fn mark() -> impl IntoView {
    html::span().class("mark").attr("aria-hidden", "true")
}

pub fn masthead(inside: Option<Inside>) -> impl IntoView {
    let phone_sized = phone_sizing();
    let sharing = RwSignal::new(false);
    let this_project = inside.as_ref().map(|inside| inside.project.clone());
    let views = inside
        .as_ref()
        .map(|inside| Views::of(&inside.project, inside.here));

    let demo_note = DemoNote::here();

    let header = html::header().class("masthead").child((
        view! {
            <A href=route::WORKSPACE attr:class="wordmark" attr:aria-label=speech::said("masthead-all-projects")>
                {mark()}
                <span>"Weaveling"</span>
            </A>
        },
        demo_note.clone().badge(),
        inside
            .zip(views.clone())
            .map(|(inside, views)| whereabouts(inside, views, phone_sized, sharing)),
        move || {
            (!phone_sized.get()).then(|| (theme::picker(), picker::picker()))
        },
        bell::bell_in_masthead(),
        accounts::account_in_masthead(),
        move || {
            phone_sized
                .get()
                .then(|| more_menu::more_menu(this_project.clone(), sharing))
        },
    ));

    (demo_note.band(), header, path::path_bar(views))
}

const PHONE: &str = "(width <= 30rem)";

fn is_phone_sized() -> bool {
    window()
        .match_media(PHONE)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

fn phone_sizing() -> RwSignal<bool> {
    let phone_sized = RwSignal::new(is_phone_sized());
    let resizing = window_event_listener(ev::resize, move |_| {
        let now = is_phone_sized();
        if phone_sized.get_untracked() != now {
            phone_sized.set(now);
        }
    });
    on_cleanup(move || resizing.remove());

    phone_sized
}

pub fn status_bar() -> impl IntoView {
    let marks = NodeRef::<html::Span>::new();
    crate::shell::status_bar_marks::told_to_the_page(marks);

    html::footer()
        .class("status-bar")
        .attr("aria-label", speech::said("status-bar"))
        .child(html::span().node_ref(marks).class("marks").child((
            Rebuilds::in_the_status_bar().view(),
            Alarm::in_the_masthead().view(),
        )))
}

/// A project's views, the one open, and how many comments are pending in it: for its tabs and for the path's switcher alike.
#[derive(Clone)]
pub struct Views {
    project: String,
    here: Option<Viewing>,
    pending: LocalResource<u32>,
}

impl Views {
    fn of(project: &str, here: Option<Viewing>) -> Self {
        let id = route::project_id(project);
        let followed = expect_context::<FollowedComments>();
        followed.follow(&id.to_string());
        let pending = LocalResource::new(move || {
            followed.track_the_work();
            let id = id.clone();

            async move {
                comments::service::pending(&comments::service::Asked::in_project(&id))
                    .await
                    .map(|pending| pending.total)
                    .unwrap_or(0)
            }
        });

        Self {
            project: project.to_owned(),
            here,
            pending,
        }
    }

    /// The views whoever is signed in may open, the writing view only for those who may write.
    fn shown(&self) -> Vec<Viewing> {
        let roles = expect_context::<Roles>();
        let writing = roles.may_write(&self.project);

        [
            Viewing::Write,
            Viewing::Read,
            Viewing::Comments,
            Viewing::Board,
            Viewing::Outline,
            Viewing::Ideas,
        ]
        .into_iter()
        .filter(|view| writing || *view != Viewing::Write)
        .collect()
    }

    fn tabs(&self) -> Vec<impl IntoView + use<>> {
        self.shown()
            .into_iter()
            .map(|view| tab(view, self.project.clone(), self.here, self.pending))
            .collect()
    }
}

fn whereabouts(
    inside: Inside,
    views: Views,
    phone_sized: RwSignal<bool>,
    sharing: RwSignal<bool>,
) -> impl IntoView {
    let Inside { project, named, .. } = inside;
    let open_project = expect_context::<OpenProject>();
    let id = route::project_id(&project);
    open_project.open(&id);
    let project = StoredValue::new(project);
    let shown = Signal::derive(move || open_project.name().unwrap_or_else(|| named.clone()));

    (
        html::div().class("whose-row").child((
            html::h1()
                .class("whose")
                .attr("title", shown)
                .child(html::span().child(shown)),
            project_details::project_details(id),
            move || (!phone_sized.get()).then(|| members_link::members_link(project.get_value())),
            sharing::share_in_masthead(
                project.get_value(),
                shown,
                sharing,
                Signal::derive(move || !phone_sized.get()),
            ),
        )),
        move || {
            (!phone_sized.get()).then(|| {
                html::nav()
                    .class("views")
                    .attr("aria-label", speech::said("masthead-views"))
                    .child(views.tabs())
            })
        },
    )
}

/// The view open, as a step of the path: a button naming it, opening a list of every view to switch to.
pub(crate) fn views_switch(views: Views, here: bool) -> impl IntoView {
    let disclosure = Disclosure::new();
    let named = views.here.map_or("masthead-views", |view| view.message());
    let pending = views.pending;

    disclosure.holder().class("views-switch").child((
        disclosure
            .button()
            .class("views-button")
            .attr("aria-current", here.then_some("page"))
            .child((
                html::span().child(speech::said(named)),
                (views.here != Some(Viewing::Comments)).then(|| counted(pending)),
                icons::mark(Icon::Open),
            )),
        disclosure.shown(move || {
            html::nav()
                .class("views-list")
                .attr("aria-label", speech::said("masthead-views"))
                .on(ev::click, move |_| disclosure.close())
                .child(views.tabs())
        }),
    ))
}

/// How many comments are still to be worked through, when there is any.
fn counted(pending: LocalResource<u32>) -> impl IntoView {
    move || {
        pending.get().filter(|count| *count > 0).map(|count| {
            let title = speech::say_with("comments-pending-tab", &[("count", count.into())]);

            view! {
                <span class="count" title=title>
                    {count.to_string()}
                </span>
            }
        })
    }
}

/// A view's tab, the comments' counting what is still to be worked through.
fn tab(
    view: Viewing,
    project: String,
    here: Option<Viewing>,
    pending: LocalResource<u32>,
) -> impl IntoView {
    let at = view.at(&project);
    let here = here == Some(view);
    let counted = (view == Viewing::Comments).then(|| counted(pending));

    view! {
        <A
            href=at
            attr:class=move || if here { "view here" } else { "view" }
            attr:data-label=speech::said(view.message())
        >
            <span>{speech::said(view.message())}</span>
            {counted}
        </A>
    }
}
