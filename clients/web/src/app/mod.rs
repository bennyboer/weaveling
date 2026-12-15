mod board;
mod feedback;
mod idea;
mod ideas;
/// The views that are loaded only when they are opened.
///
/// The code of each view is in its own chunk, which is fetched the first time the view is opened.
/// So opening Weaveling does not wait for any of them.
/// Because of this, every build is split with `--split`.
mod lazy;
mod members;
mod missing;
mod outline;
mod project_page;
mod read;
mod trash;
mod workspace;
mod write;

use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::{Lazy, hooks, path};

use crate::accounts::deletion_pending::DeletionPendingPage;
use crate::accounts::invitation::InvitationPage;
use crate::accounts::sign_in::SignInPage;
use crate::accounts::unreachable::UnreachablePage;
use crate::accounts::your_account::YourAccountPage;
use crate::accounts::{CurrentSession, Screen, SignInState};
use crate::app::lazy::{
    BoardRoute, FeedbackPieceRoute, FeedbackRoute, IdeaRoute, IdeasRoute, InstanceAccountsRoute,
    InstanceInvitationsRoute, InstanceRoute, InstanceStorageRoute, LooseScenesRoute,
    MembersInvitedRoute, MembersRoute, OutlineRoute, ProjectRoute, ReadRoute, SecurityRoute,
    StorageRoute, WriteRoute,
};
use crate::app::missing::MissingPage;
use crate::app::trash::{TrashPage, TrashPageProps};
use crate::app::workspace::{WorkspacePage, WorkspacePageProps};
use crate::blocking::blocked::BlockedPage;
use crate::feedback::followed::FollowedFeedback;
use crate::guests;
use crate::guests::reading::SharedSubjectPage;
use crate::guests::shared_with_you::{SharedWithYouPage, SharedWithYouPageProps};
use crate::members::person::PersonPage;
use crate::members::roles::Roles;
use crate::notifications::settings::NotificationSettingsPage;
use crate::projects::open_project::OpenProject;
use crate::projects::overlays::Overlays;
use crate::projects::workspace::Workspace;
use crate::quiet_note;
use crate::quiet_note::QuietNote;
use crate::route;
use crate::setup::SetUpPage;
use crate::shell;
use crate::speech::Speech;

#[component]
pub fn App() -> impl IntoView {
    let overlays = Overlays::none();
    let session = CurrentSession::asked();
    let screen = session.screen();
    provide_context(OpenProject::none());
    let speech = Speech::heard();
    provide_context(speech);
    provide_context(QuietNote::none());
    provide_context(session);
    provide_context(Roles::followed());
    provide_context(FollowedFeedback::none());
    crate::accounts::follow_the_accounts_language(session, speech);

    window_event_listener(ev::click, move |_| overlays.close_menu());
    window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            overlays.close_all();
        }
    });

    view! {
        <Router>
            <Screens overlays session screen />
            {shell::status_bar()}
            {quiet_note::quiet_note()}
            {crate::accounts::recovery_note()}
        </Router>
    }
}

/// A page that is shown the same whether someone is signed in or not.
/// These are the guests' pages, the page that stops mail and the one where an address sees what it blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Following {
    Shared(String),
    OwnLink(String),
    SignInOnce,
    GuestReading,
    GuestForget,
    GuestForgotten,
    Unsubscribe,
    BlockedAddress,
}

/// What fills the window: the page a link to a reading copy, or a guest's own link, leads to, or the guest's view,
/// signed in or not; else as the session stands, sign-in, work and the rest.
#[component]
fn Screens(overlays: Overlays, session: CurrentSession, screen: Memo<Screen>) -> impl IntoView {
    let location = hooks::use_location();
    let following = Memo::new(move |_| {
        location.pathname.with(|path| {
            if path == route::GUEST_READING {
                return Some(Following::GuestReading);
            }
            if path == route::GUEST_SIGN_IN {
                return Some(Following::SignInOnce);
            }
            if path == route::GUEST_FORGET {
                return Some(Following::GuestForget);
            }
            if path == route::GUEST_FORGOTTEN {
                return Some(Following::GuestForgotten);
            }
            if path == route::UNSUBSCRIBE {
                return Some(Following::Unsubscribe);
            }
            if path == route::BLOCKED_ADDRESS {
                return Some(Following::BlockedAddress);
            }
            path.strip_prefix("/shared/")
                .map(|token| Following::Shared(token.to_owned()))
                .or_else(|| {
                    path.strip_prefix("/guest/")
                        .map(|token| Following::OwnLink(token.to_owned()))
                })
        })
    });

    move || match (screen.get(), following.get()) {
        (Screen::Blank, _) => ().into_any(),
        (Screen::Unreachable, _) => view! { <UnreachablePage /> }.into_any(),
        (_, Some(Following::Shared(token))) => guests::joining::invited_page(token).into_any(),
        (_, Some(Following::OwnLink(token))) => {
            guests::coming_back::came_back_page(token).into_any()
        }
        (_, Some(Following::SignInOnce)) => {
            let token = location.hash.get_untracked();
            let leads_to = location.query.with_untracked(|query| query.get("feedback"));
            guests::coming_back::signed_in_once_page(
                token.trim_start_matches('#').to_owned(),
                leads_to,
            )
            .into_any()
        }
        (_, Some(Following::GuestReading)) => guests::reading::guest_reading_page().into_any(),
        (_, Some(Following::GuestForget)) => {
            let token = location.hash.get_untracked();
            guests::forgetting::forget_page(token.trim_start_matches('#').to_owned()).into_any()
        }
        (_, Some(Following::GuestForgotten)) => guests::forgetting::forgotten_page().into_any(),
        (_, Some(Following::Unsubscribe)) => {
            let token = location.hash.get_untracked();
            crate::notifications::unsubscribing::unsubscribed_page(
                token.trim_start_matches('#').to_owned(),
            )
            .into_any()
        }
        (_, Some(Following::BlockedAddress)) => {
            let token = location.hash.get_untracked();
            crate::blocking::address::blocked_address_page(token.trim_start_matches('#').to_owned())
                .into_any()
        }
        (Screen::SignIn, None) => view! { <SignInPage /> }.into_any(),
        (Screen::DeletionPending, None) => view! { <DeletionPendingPage /> }.into_any(),
        (Screen::Work, None) => work(overlays, session).into_any(),
    }
}

fn work(overlays: Overlays, session: CurrentSession) -> impl IntoView {
    let with_accounts = untrack(|| matches!(session.state(), SignInState::SignedIn(_)));
    let workspace = Workspace::listing(with_accounts);

    view! {
        <Routes fallback=MissingPage>
            <Route
                path=path!("/")
                view=move || WorkspacePage(WorkspacePageProps {
                    workspace,
                    overlays,
                    with_accounts,
                })
            />
            <Route path=path!("/trash") view=move || TrashPage(TrashPageProps { workspace }) />
            <Route
                path=path!("/shared-with-you")
                view=move || SharedWithYouPage(SharedWithYouPageProps { with_accounts })
            />
            <Route path=path!("/shared-with-you/:kind/:id") view=SharedSubjectPage />
            <Route path=path!("/invitation") view=InvitationPage />
            <Route path=path!("/setup") view=SetUpPage />
            <Route path=path!("/account") view=YourAccountPage />
            <Route path=path!("/people/:account") view=PersonPage />
            <Route path=path!("/account/security") view={Lazy::<SecurityRoute>::new()} />
            <Route path=path!("/account/storage") view={Lazy::<StorageRoute>::new()} />
            <Route path=path!("/account/notifications") view=NotificationSettingsPage />
            <Route path=path!("/account/blocked") view=BlockedPage />
            <Route path=path!("/instance") view={Lazy::<InstanceRoute>::new()} />
            <Route path=path!("/instance/accounts") view={Lazy::<InstanceAccountsRoute>::new()} />
            <Route path=path!("/instance/invitations") view={Lazy::<InstanceInvitationsRoute>::new()} />
            <Route path=path!("/instance/storage") view={Lazy::<InstanceStorageRoute>::new()} />
            <Route path=path!("/projects/:project") view={Lazy::<ProjectRoute>::new()} />
            <Route path=path!("/projects/:project/board") view={Lazy::<BoardRoute>::new()} />
            <Route path=path!("/projects/:project/outline") view={Lazy::<OutlineRoute>::new()} />
            <Route path=path!("/projects/:project/ideas") view={Lazy::<IdeasRoute>::new()} />
            <Route path=path!("/projects/:project/feedback") view={Lazy::<FeedbackRoute>::new()} />
            <Route path=path!("/projects/:project/feedback/:piece") view={Lazy::<FeedbackPieceRoute>::new()} />
            <Route path=path!("/projects/:project/members") view={Lazy::<MembersRoute>::new()} />
            <Route path=path!("/projects/:project/members/invited") view={Lazy::<MembersInvitedRoute>::new()} />
            <Route path=path!("/projects/:project/write") view={Lazy::<WriteRoute>::new()} />
            <Route path=path!("/projects/:project/write/loose") view={Lazy::<LooseScenesRoute>::new()} />
            <Route path=path!("/projects/:project/read") view={Lazy::<ReadRoute>::new()} />
            <Route path=path!("/projects/:project/read/:copy") view={Lazy::<ReadRoute>::new()} />
            <Route path=path!("/projects/:project/ideas/:idea") view={Lazy::<IdeaRoute>::new()} />
        </Routes>
    }
}
