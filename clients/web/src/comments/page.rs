use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, html};
use leptos_router::hooks;

use crate::comments::column::Allowed;
use crate::comments::comment_shown;
use crate::comments::followed::FollowedComments;
use crate::comments::mentioning::Mentionable;
use crate::comments::model::{Comment, CommentId};
use crate::comments::piece_shown;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::comments::view;
use crate::readings::model::WorkOutline;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::shared::browser::route;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// What the page holds of its piece: nothing yet, the piece, or word that it is not there for whoever looks.
#[derive(Clone, PartialEq)]
enum Held {
    Asking,
    Shown(Box<Comment>),
    NotThere,
}

/// One comment on a page of its own, so it can be linked to and shared:
/// shown as the comments view shows it, with its thread open, and kept as it changes for as long as it is open.
/// A reply is shown in its thread, under the comment the thread began with, and pointed out there.
pub fn comment(project: String, piece: CommentId) -> impl IntoView {
    CommentOnItsPage::on_its_page(project, piece).view()
}

/// A comment on its own page, as the page holds it, with what tells where it was given.
/// Built once, it asks for the piece and asks again whenever it is heard to change.
#[derive(Clone, Copy)]
struct CommentOnItsPage {
    /// The project as the address names it.
    project: StoredValue<String>,
    /// The piece the page was opened at, which may be a reply.
    asked: StoredValue<CommentId>,
    held: RwSignal<Held>,
    /// The reply pointed out in the thread, where the page was opened at one.
    pointed_out: StoredValue<Option<CommentId>>,
    copies: LocalResource<HashMap<ReadingCopyId, ListedReadingCopy>>,
    work: RwSignal<Option<WorkOutline>>,
    allowed: Allowed,
}

impl CommentOnItsPage {
    fn on_its_page(project: String, piece: CommentId) -> Self {
        let trashing = Trashing::in_project(&project);
        provide_context(trashing.clone());
        provide_context(thread::Threads::here(Some(trashing)));
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let work = RwSignal::new(None::<WorkOutline>);
        let copies = view::copies_listed(&id);
        view::read_into(&id, work);
        let page = Self {
            asked: StoredValue::new(piece),
            held: RwSignal::new(Held::Asking),
            pointed_out: StoredValue::new(None),
            copies,
            work,
            allowed: Allowed::in_project(&project),
            project: StoredValue::new(project),
        };
        page.ask();
        page.follow_as_it_changes();

        page
    }

    /// Asks for the piece as whoever looks finds it, a reply in its thread; one not there for them, or not any more, says so.
    fn ask(self) {
        let piece = self.asked.get_value();
        leptos::task::spawn_local(async move {
            let found = service::on_its_page(&piece).await;
            if let Ok(Some((_, reply))) = &found {
                self.pointed_out.set_value(reply.clone());
            }
            _ = self.held.try_set(match found {
                Ok(Some((shown, _))) => Held::Shown(Box::new(shown)),
                _ => Held::NotThere,
            });
        });
    }

    /// Asks for the piece again when it, or the comment its thread began with, is heard to change,
    /// and says it is not there once either is heard to go.
    fn follow_as_it_changes(self) {
        let followed = expect_context::<FollowedComments>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() {
                return;
            }
            let shown = self.held.with_untracked(|held| match held {
                Held::Shown(shown) => Some(shown.id.clone()),
                _ => None,
            });
            let gone = self.asked.with_value(|piece| {
                [Some(piece), shown.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|one| heard.is_gone(one))
            });
            if gone {
                self.held.set(Held::NotThere);
            } else if heard.missed
                || shown.is_some_and(|root| heard.changed_on_the_work().contains(&root))
            {
                self.ask();
            }
        });
    }

    /// The piece as the server now holds it takes the place of the one shown.
    fn shown_anew(self, piece: Comment) {
        _ = self.held.try_set(Held::Shown(Box::new(piece)));
    }

    fn view(self) -> impl IntoView {
        html::div()
            .class("column comments-view comments-piece")
            .child((
                html::a()
                    .class("back")
                    .href(self.project.with_value(|project| route::comments(project)))
                    .child((
                        icons::mark(Icon::Back),
                        html::span().child(speech::said("comments-all")),
                    )),
                move || match self.held.get() {
                    Held::Asking => ().into_any(),
                    Held::NotThere => html::p()
                        .class("nothing-yet")
                        .child(speech::said("comments-piece-not-there"))
                        .into_any(),
                    Held::Shown(piece) => ShownPiece::of(*piece, self).view().into_any(),
                },
            ))
    }
}

/// The piece itself: who gave it and when, what it is about and where it opens, what it says,
/// its done mark and its deletion for whoever may, and its thread, open.
#[derive(Clone, Copy)]
struct ShownPiece {
    piece: StoredValue<Comment>,
    page: CommentOnItsPage,
    marking_done: Action<bool, ()>,
    deleting: Action<(), ()>,
    /// Whether it shows as done: at once when marked, back as it was if marking failed.
    shown_done: RwSignal<bool>,
}

impl ShownPiece {
    fn of(piece: Comment, page: CommentOnItsPage) -> Self {
        let done = piece.done;
        let shown_done = RwSignal::new(done);
        let piece = StoredValue::new(piece);
        let id = move || piece.with_value(|piece| piece.id.clone());
        let navigate = StoredValue::new(hooks::use_navigate());
        let all_comments = page.project.with_value(|project| route::comments(project));
        let trashing = Trashing::here();

        Self {
            piece,
            page,
            marking_done: Action::new_local(move |marked_done: &bool| {
                let (id, marked_done) = (id(), *marked_done);
                shown_done.set(marked_done);

                async move {
                    match service::mark_done(&id, marked_done).await {
                        Ok(marked) => page.shown_anew(marked),
                        Err(_) => _ = shown_done.try_set(done),
                    }
                }
            }),
            deleting: Action::new_local(move |_: &()| {
                let (id, all_comments, trashing) = (id(), all_comments.clone(), trashing.clone());

                async move {
                    if service::delete(&id).await.is_ok() {
                        navigate.with_value(|navigate| navigate(&all_comments, Default::default()));
                        if let Some(trashing) = trashing {
                            trashing.tell("comments-trashed", &id, || {});
                        }
                    }
                }
            }),
            shown_done,
        }
    }

    /// Its own page, under the project.
    fn page(self) -> String {
        self.page.project.with_value(|project| {
            self.piece
                .with_value(|piece| route::comment(project, &piece.id))
        })
    }

    fn view(self) -> impl IntoView {
        let (about, said_on, opened) = self.piece.with_value(|piece| {
            self.page.project.with_value(|project| {
                view::told_of(piece, project, self.page.copies, self.page.work)
            })
        });

        self.piece.with_value(|piece| {
            html::div().class("comments-list").child(
                html::article().class("note").child((
                    html::div()
                        .class("meta")
                        .child((piece_shown::who(piece), about)),
                    said_on,
                    comment_shown::said(&piece.text, piece.erased),
                    self.foot(opened),
                    thread::thread_opened(
                        piece.id.clone(),
                        piece.replies,
                        self.page.pointed_out.get_value(),
                        thread::ReadByGuests::of(piece, false),
                    ),
                )),
            )
        })
    }

    /// Under what it says: where it opens, the link to share it, deleting it, and its mark done.
    fn foot(self, opened: AnyView) -> impl IntoView {
        let allowed = self.page.allowed;
        let (yours, done) = self.piece.with_value(|piece| (piece.by_you, piece.done));

        html::div().class("note-foot").child((
            opened,
            piece_shown::piece_links(self.page(), false),
            move || {
                (yours || allowed.deleting.get())
                    .then(|| piece_shown::trashing_given("comments-delete-comment", self.deleting))
            },
            piece_shown::done_mark(done, self.shown_done, self.marking_done, allowed.marking),
        ))
    }
}
