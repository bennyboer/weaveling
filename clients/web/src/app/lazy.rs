use leptos::prelude::*;
use leptos_router::{LazyRoute, lazy_route};

use crate::accounts::security::SecurityPage;
use crate::accounts::your_account::YourAccountPage;
use crate::app::board::BoardPage;
use crate::app::feedback::{FeedbackPage, FeedbackPiecePage};
use crate::app::idea::IdeaPage;
use crate::app::ideas::IdeasPage;
use crate::app::members::{MembersInvitedPage, MembersPage};
use crate::app::outline::OutlinePage;
use crate::app::project_trash::ProjectTrashPage;
use crate::app::read::ReadPage;
use crate::app::trash::{TrashPage, TrashPageProps};
use crate::app::write::{LooseScenesPage, ProjectPage, WritePage};
use crate::assets::storage_page::StoragePage;
use crate::blocking::blocked::BlockedPage;
use crate::guests::reading::SharedSubjectPage;
use crate::guests::shared_with_you::{SharedWithYouPage, SharedWithYouPageProps};
use crate::instance::{
    InstanceAccountsPage, InstanceInvitationsPage, InstancePage, InstanceStoragePage,
};
use crate::members::person::PersonPage;
use crate::notifications::settings::NotificationSettingsPage;
use crate::projects::workspace::Workspace;

/// What the pages beside the workspace are opened with: the projects listed,
/// and whether there are accounts.
#[derive(Clone, Copy)]
pub struct WorkspaceOpened {
    pub workspace: Workspace,
    pub with_accounts: bool,
}

/// A project, opened at its first view.
#[derive(Clone)]
pub struct ProjectRoute;

#[lazy_route]
impl LazyRoute for ProjectRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        ProjectPage().into_any()
    }
}

/// The writing view.
/// It is shown only after the editor is fetched too.
/// Fetching the editor starts at the same time as fetching the view's own code.
#[derive(Clone)]
pub struct WriteRoute {
    editor: LocalResource<()>,
}

#[lazy_route]
impl LazyRoute for WriteRoute {
    fn data() -> Self {
        Self {
            editor: with_the_editor(),
        }
    }

    fn view(this: Self) -> AnyView {
        (move || this.editor.get().map(|()| WritePage())).into_any()
    }
}

/// The scenes that are not in the book.
/// They are shown only after the editor is fetched too.
#[derive(Clone)]
pub struct LooseScenesRoute {
    editor: LocalResource<()>,
}

#[lazy_route]
impl LazyRoute for LooseScenesRoute {
    fn data() -> Self {
        Self {
            editor: with_the_editor(),
        }
    }

    fn view(this: Self) -> AnyView {
        (move || this.editor.get().map(|()| LooseScenesPage())).into_any()
    }
}

fn with_the_editor() -> LocalResource<()> {
    LocalResource::new(crate::scenes::prose::editor_loaded)
}

/// The reading view, of the book as it is written now.
#[derive(Clone)]
pub struct ReadRoute;

#[lazy_route]
impl LazyRoute for ReadRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        ReadPage().into_any()
    }
}

/// The board.
#[derive(Clone)]
pub struct BoardRoute;

#[lazy_route]
impl LazyRoute for BoardRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        BoardPage().into_any()
    }
}

/// The outline.
#[derive(Clone)]
pub struct OutlineRoute;

#[lazy_route]
impl LazyRoute for OutlineRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        OutlinePage().into_any()
    }
}

/// The feedback given on the project.
#[derive(Clone)]
pub struct FeedbackRoute;

#[lazy_route]
impl LazyRoute for FeedbackRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        FeedbackPage().into_any()
    }
}

/// A piece of feedback on a page of its own.
#[derive(Clone)]
pub struct FeedbackPieceRoute;

#[lazy_route]
impl LazyRoute for FeedbackPieceRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        FeedbackPiecePage().into_any()
    }
}

/// The ideas.
#[derive(Clone)]
pub struct IdeasRoute;

#[lazy_route]
impl LazyRoute for IdeasRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        IdeasPage().into_any()
    }
}

/// One idea.
#[derive(Clone)]
pub struct IdeaRoute;

#[lazy_route]
impl LazyRoute for IdeaRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        IdeaPage().into_any()
    }
}

/// A project's members.
#[derive(Clone)]
pub struct MembersRoute;

#[lazy_route]
impl LazyRoute for MembersRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        MembersPage().into_any()
    }
}

/// The people invited into a project.
#[derive(Clone)]
pub struct MembersInvitedRoute;

#[lazy_route]
impl LazyRoute for MembersInvitedRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        MembersInvitedPage().into_any()
    }
}

/// The account's security.
#[derive(Clone)]
pub struct SecurityRoute;

#[lazy_route]
impl LazyRoute for SecurityRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        SecurityPage().into_any()
    }
}

/// The account's uploads and the storage they use.
#[derive(Clone)]
pub struct StorageRoute;

#[lazy_route]
impl LazyRoute for StorageRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        StoragePage().into_any()
    }
}

/// The page for operating this Weaveling instance.
#[derive(Clone)]
pub struct InstanceRoute;

#[lazy_route]
impl LazyRoute for InstanceRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        InstancePage().into_any()
    }
}

/// The accounts of this Weaveling instance.
#[derive(Clone)]
pub struct InstanceAccountsRoute;

#[lazy_route]
impl LazyRoute for InstanceAccountsRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        InstanceAccountsPage().into_any()
    }
}

/// The invitations of this Weaveling instance.
#[derive(Clone)]
pub struct InstanceInvitationsRoute;

#[lazy_route]
impl LazyRoute for InstanceInvitationsRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        InstanceInvitationsPage().into_any()
    }
}

/// The storage the instance and its accounts use.
#[derive(Clone)]
pub struct InstanceStorageRoute;

#[lazy_route]
impl LazyRoute for InstanceStorageRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        InstanceStoragePage().into_any()
    }
}

/// The projects in the trash.
#[derive(Clone)]
pub struct TrashRoute {
    workspace: Workspace,
}

#[lazy_route]
impl LazyRoute for TrashRoute {
    fn data() -> Self {
        Self {
            workspace: expect_context::<WorkspaceOpened>().workspace,
        }
    }

    fn view(this: Self) -> AnyView {
        TrashPage(TrashPageProps {
            workspace: this.workspace,
        })
        .into_any()
    }
}

/// What others shared with the account.
#[derive(Clone)]
pub struct SharedWithYouRoute {
    with_accounts: bool,
}

#[lazy_route]
impl LazyRoute for SharedWithYouRoute {
    fn data() -> Self {
        Self {
            with_accounts: expect_context::<WorkspaceOpened>().with_accounts,
        }
    }

    fn view(this: Self) -> AnyView {
        SharedWithYouPage(SharedWithYouPageProps {
            with_accounts: this.with_accounts,
        })
        .into_any()
    }
}

/// The guest's view, of the one reading copy a guest signed in on this device joined.
/// It lies outside the router's routes, as it is shown the same whether an account is signed in or not.
#[derive(Clone)]
pub struct GuestReadingRoute;

#[lazy_route]
impl LazyRoute for GuestReadingRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        crate::guests::reading::guest_reading_page().into_any()
    }
}

/// One thing shared with the account, read as a guest reads it.
#[derive(Clone)]
pub struct SharedSubjectRoute;

#[lazy_route]
impl LazyRoute for SharedSubjectRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        SharedSubjectPage().into_any()
    }
}

/// The account itself.
#[derive(Clone)]
pub struct YourAccountRoute;

#[lazy_route]
impl LazyRoute for YourAccountRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        YourAccountPage().into_any()
    }
}

/// Another person, as the account knows them.
#[derive(Clone)]
pub struct PersonRoute;

#[lazy_route]
impl LazyRoute for PersonRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        PersonPage().into_any()
    }
}

/// How the account is told of what happens.
#[derive(Clone)]
pub struct NotificationSettingsRoute;

#[lazy_route]
impl LazyRoute for NotificationSettingsRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        NotificationSettingsPage().into_any()
    }
}

/// Those the account blocked.
#[derive(Clone)]
pub struct BlockedRoute;

#[lazy_route]
impl LazyRoute for BlockedRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        BlockedPage().into_any()
    }
}

/// The trash of one project: its deleted scenes and ideas.
#[derive(Clone)]
pub struct ProjectTrashRoute;

#[lazy_route]
impl LazyRoute for ProjectTrashRoute {
    fn data() -> Self {
        Self
    }

    fn view(_: Self) -> AnyView {
        ProjectTrashPage().into_any()
    }
}
