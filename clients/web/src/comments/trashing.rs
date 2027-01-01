use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;

use crate::comments::model::CommentId;
use crate::members::roles::Roles;
use crate::shared::browser::route;
use crate::shared::components::toasts::Toasts;
use crate::shared::networking::http::ApiError;
use crate::speech;
use crate::trash::told::WentIntoTheTrash;

/// How a member's comment goes into the project's trash: the toast that tells it,
/// and the way to the trash for whoever may open it. It is made as the view holding the comment opens,
/// as only then the router can be asked for the way.
#[derive(Clone)]
pub(crate) struct Trashing {
    toasts: Toasts,
    open_trash: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Trashing {
    /// In a project, whose owners and authors may open its trash.
    pub(crate) fn in_project(project: &str) -> Self {
        let may_open = expect_context::<Roles>().may_write(project);

        Self {
            toasts: expect_context::<Toasts>(),
            open_trash: may_open
                .then(|| crate::trash::told::opening_the_trash(&route::project_id(project))),
        }
    }

    /// Where a comment's page or list is shown in a project, as its view provided it.
    pub(crate) fn here() -> Option<Self> {
        use_context::<Self>()
    }

    /// Tells that a comment went into the trash, with an Undo that takes it out again
    /// and then brings it back where it was shown. Where that is refused, another toast says so.
    pub(crate) fn tell(
        &self,
        told: &'static str,
        comment: &CommentId,
        brought_back: impl Fn() + Send + Sync + 'static,
    ) {
        let comment = comment.to_string();
        let brought_back = Arc::new(brought_back);
        let toasts = self.toasts;
        let refused =
            Arc::new(move |_: ApiError| toasts.tell(speech::say("comments-restore-refused")));

        crate::trash::told::tell(
            self.toasts,
            WentIntoTheTrash {
                saying: Arc::new(move || speech::say(told)),
                undo: Arc::new(move || {
                    let (comment, brought_back, refused) =
                        (comment.clone(), brought_back.clone(), refused.clone());
                    task::spawn_local(async move {
                        match crate::comments::service::restore(&comment).await {
                            Ok(()) => brought_back(),
                            Err(failure) => refused(failure),
                        }
                    });
                }),
                open_trash: self.open_trash.clone(),
            },
        );
    }
}
