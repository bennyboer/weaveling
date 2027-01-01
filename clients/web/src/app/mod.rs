mod board;
mod comments;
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
mod newer_build;
mod outline;
mod project_page;
mod project_trash;
mod read;
mod trash;
mod workspace;
mod write;

use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::location::Location;
use leptos_router::{Lazy, LazyRoute, hooks, path};

use crate::accounts::deletion_pending::DeletionPendingPage;
use crate::accounts::invitation::InvitationPage;
use crate::accounts::sign_in::SignInPage;
use crate::accounts::unreachable::UnreachablePage;
use crate::accounts::{CurrentSession, Screen, SignInState};
use crate::app::comments::FeedbackAddressMovedPage;
use crate::app::lazy::{
    BlockedRoute, BoardRoute, CommentRoute, CommentsRoute, GuestReadingRoute, IdeaRoute,
    IdeasRoute, InstanceAccountsRoute, InstanceInvitationsRoute, InstanceRoute,
    InstanceStorageRoute, LooseScenesRoute, MembersInvitedRoute, MembersRoute,
    NotificationSettingsRoute, OutlineRoute, PersonRoute, ProjectRoute, ProjectTrashRoute,
    ReadRoute, SecurityRoute, SharedSubjectRoute, SharedWithYouRoute, StorageRoute, TrashRoute,
    WorkspaceOpened, WriteRoute, YourAccountRoute,
};
use crate::app::missing::MissingPage;
use crate::app::workspace::{WorkspacePage, WorkspacePageProps};
use crate::comments::followed::FollowedComments;
use crate::guests;
use crate::instance::setup::SetUpPage;
use crate::members::roles::Roles;
use crate::projects::open_project::OpenProject;
use crate::projects::overlays::Overlays;
use crate::projects::workspace::Workspace;
use crate::shared::browser::route;
use crate::shared::components::toasts;
use crate::shared::components::toasts::Toasts;
use crate::shared::networking::unsent::Unsent;
use crate::shell;
use crate::speech::Speech;
use crate::writing::section_shown::SectionsToShow;

#[component]
pub fn App() -> impl IntoView {
    let overlays = Overlays::none();
    let session = CurrentSession::asked();
    let screen = session.screen();
    provide_context(OpenProject::none());
    provide_context(SectionsToShow::none());
    let speech = Speech::heard();
    provide_context(speech);
    provide_context(Toasts::none());
    provide_context(Unsent::nothing());
    provide_context(session);
    provide_context(Roles::followed());
    provide_context(FollowedComments::none());
    crate::accounts::follow_the_accounts_language(session, speech);
    crate::app::newer_build::offering_a_newer_build();

    window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            overlays.close_all();
        }
    });

    view! {
        <Router>
            <ErrorBoundary fallback=|_| crate::app::newer_build::outdated_tab_page()>
                {crate::app::screens(overlays, session, screen)}
            </ErrorBoundary>
            {shell::status_bar()}
            {toasts::toasts()}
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
fn screens(overlays: Overlays, session: CurrentSession, screen: Memo<Screen>) -> impl IntoView {
    let location = hooks::use_location();
    let following = Memo::new(move |_| {
        let hash = location.hash.get();
        location
            .pathname
            .with(|path| crate::app::following_at(path, hash.trim_start_matches('#')))
    });

    move || match (screen.get(), following.get()) {
        (Screen::Blank, _) => ().into_any(),
        (Screen::Unreachable, _) => view! { <UnreachablePage /> }.into_any(),
        (_, Some(following)) => crate::app::followed_page(following, &location).into_any(),
        (Screen::SignIn, None) => view! { <SignInPage /> }.into_any(),
        (Screen::DeletionPending, None) => view! { <DeletionPendingPage /> }.into_any(),
        (Screen::Work, None) => work(overlays, session).into_any(),
    }
}

/// The page shown the same whether someone is signed in or not, that a path leads to, if it leads to one;
/// a link to a reading copy and a guest's own link carry their token after the `#`.
fn following_at(path: &str, hash: &str) -> Option<Following> {
    let page = match path {
        route::SHARED => Following::Shared(hash.to_owned()),
        route::GUEST => Following::OwnLink(hash.to_owned()),
        route::GUEST_READING => Following::GuestReading,
        route::GUEST_SIGN_IN => Following::SignInOnce,
        route::GUEST_FORGET => Following::GuestForget,
        route::GUEST_FORGOTTEN => Following::GuestForgotten,
        route::UNSUBSCRIBE => Following::Unsubscribe,
        route::BLOCKED_ADDRESS => Following::BlockedAddress,
        _ => return None,
    };

    Some(page)
}

/// A page shown the same whether someone is signed in or not; those reached by a link in a mail
/// take its token from after the `#`.
fn followed_page(following: Following, location: &Location) -> AnyView {
    let token = move || {
        location
            .hash
            .get_untracked()
            .trim_start_matches('#')
            .to_owned()
    };

    match following {
        Following::Shared(token) => guests::joining::invited_page(token).into_any(),
        Following::OwnLink(token) => guests::coming_back::came_back_page(token).into_any(),
        Following::SignInOnce => {
            let leads_to = location.query.with_untracked(|query| query.get("comment"));
            guests::coming_back::signed_in_once_page(token(), leads_to).into_any()
        }
        Following::GuestReading => {
            Suspend::new(GuestReadingRoute::view(GuestReadingRoute::data())).into_any()
        }
        Following::GuestForget => guests::forgetting::forget_page(token()).into_any(),
        Following::GuestForgotten => guests::forgetting::forgotten_page().into_any(),
        Following::Unsubscribe => {
            crate::blocking::unsubscribing::unsubscribed_page(token()).into_any()
        }
        Following::BlockedAddress => {
            crate::blocking::address::blocked_address_page(token()).into_any()
        }
    }
}

fn work(overlays: Overlays, session: CurrentSession) -> impl IntoView {
    let with_accounts = untrack(|| matches!(session.state(), SignInState::SignedIn(_)));
    let workspace = Workspace::listing(with_accounts);
    provide_context(WorkspaceOpened {
        workspace,
        with_accounts,
    });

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
            <Route path=path!("/trash") view={Lazy::<TrashRoute>::new()} />
            <Route path=path!("/shared-with-you") view={Lazy::<SharedWithYouRoute>::new()} />
            <Route path=path!("/shared-with-you/:kind/:id") view={Lazy::<SharedSubjectRoute>::new()} />
            <Route path=path!("/invitation") view=InvitationPage />
            <Route path=path!("/setup") view=SetUpPage />
            <Route path=path!("/account") view={Lazy::<YourAccountRoute>::new()} />
            <Route path=path!("/people/:account") view={Lazy::<PersonRoute>::new()} />
            <Route path=path!("/account/security") view={Lazy::<SecurityRoute>::new()} />
            <Route path=path!("/account/storage") view={Lazy::<StorageRoute>::new()} />
            <Route path=path!("/account/notifications") view={Lazy::<NotificationSettingsRoute>::new()} />
            <Route path=path!("/account/blocked") view={Lazy::<BlockedRoute>::new()} />
            <Route path=path!("/instance") view={Lazy::<InstanceRoute>::new()} />
            <Route path=path!("/instance/accounts") view={Lazy::<InstanceAccountsRoute>::new()} />
            <Route path=path!("/instance/invitations") view={Lazy::<InstanceInvitationsRoute>::new()} />
            <Route path=path!("/instance/storage") view={Lazy::<InstanceStorageRoute>::new()} />
            <Route path=path!("/projects/:project") view={Lazy::<ProjectRoute>::new()} />
            <Route path=path!("/projects/:project/board") view={Lazy::<BoardRoute>::new()} />
            <Route path=path!("/projects/:project/outline") view={Lazy::<OutlineRoute>::new()} />
            <Route path=path!("/projects/:project/ideas") view={Lazy::<IdeasRoute>::new()} />
            <Route path=path!("/projects/:project/comments") view={Lazy::<CommentsRoute>::new()} />
            <Route path=path!("/projects/:project/comments/:comment") view={Lazy::<CommentRoute>::new()} />
            <Route path=path!("/projects/:project/feedback") view=FeedbackAddressMovedPage />
            <Route path=path!("/projects/:project/feedback/:comment") view=FeedbackAddressMovedPage />
            <Route path=path!("/projects/:project/members") view={Lazy::<MembersRoute>::new()} />
            <Route path=path!("/projects/:project/members/invited") view={Lazy::<MembersInvitedRoute>::new()} />
            <Route path=path!("/projects/:project/write") view={Lazy::<WriteRoute>::new()} />
            <Route path=path!("/projects/:project/write/loose") view={Lazy::<LooseScenesRoute>::new()} />
            <Route path=path!("/projects/:project/read") view={Lazy::<ReadRoute>::new()} />
            <Route path=path!("/projects/:project/read/:copy") view={Lazy::<ReadRoute>::new()} />
            <Route path=path!("/projects/:project/ideas/:idea") view={Lazy::<IdeaRoute>::new()} />
            <Route path=path!("/projects/:project/trash") view={Lazy::<ProjectTrashRoute>::new()} />
        </Routes>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_leads_to_the_page_shown_whether_signed_in_or_not() {
        // expect: each fixed path leads to its own page
        for (path, page) in [
            (route::GUEST_READING, Following::GuestReading),
            (route::GUEST_SIGN_IN, Following::SignInOnce),
            (route::GUEST_FORGET, Following::GuestForget),
            (route::GUEST_FORGOTTEN, Following::GuestForgotten),
            (route::UNSUBSCRIBE, Following::Unsubscribe),
            (route::BLOCKED_ADDRESS, Following::BlockedAddress),
        ] {
            assert_eq!(crate::app::following_at(path, ""), Some(page), "{path}");
        }
        // and: a shared link and a guest's own link carry their token after the `#`
        assert_eq!(
            crate::app::following_at(route::SHARED, "token_1"),
            Some(Following::Shared("token_1".to_owned()))
        );
        assert_eq!(
            crate::app::following_at(route::GUEST, "token_2"),
            Some(Following::OwnLink("token_2".to_owned()))
        );
        // and: a token in the path leads to none of them, as it would reach the logs
        assert_eq!(crate::app::following_at("/shared/token_1", ""), None);
        assert_eq!(crate::app::following_at("/guest/token_2", ""), None);
        // and: any other path leads to none of them
        assert_eq!(crate::app::following_at("/projects/project_1", ""), None);
    }
}
