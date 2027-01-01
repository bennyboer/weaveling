/// What the view is asked to show, and what it may be narrowed to.
mod chosen;
/// The pieces the view lists, a page at a time.
mod listed;
/// A piece listed in the comments view.
mod listed_piece;
/// The pickers that narrow the comments to one thing or one giver.
mod pickers;
/// What a piece is about, told for the comments view and a piece's own page.
mod told;

pub(crate) use told::{copies_listed, read_into, told_of};

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::Allowed;
use crate::comments::followed::FollowedComments;
use crate::comments::mentioning::Mentionable;
use crate::comments::model::Giver;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::comments::view::chosen::{Chosen, Showing};
use crate::comments::view::listed::{Listed, Paged};
use crate::comments::view::listed_piece::ListedPiece;
use crate::readings::model::WorkOutline;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::speech;
use crate::writing::section_shown::{Choice, SectionsToShow};

/// The comments view: every piece submitted in the project, in every copy, newest first unless asked,
/// what is pending unless asked, a page at a time; each with who gave it, when, in which copy and on what,
/// marked done there by whoever may write, and opened at its place in its copy.
pub fn comments_view(project: String) -> impl IntoView {
    CommentsView::in_project(project).view()
}

/// The project's comments as the view shows it: what is chosen, the pieces listed, and what is known around them,
/// the project's copies, its givers and how many pieces are pending.
/// Built once, it asks anew whenever the choice changes and follows what is heard about the work's comments.
#[derive(Clone, Copy)]
struct CommentsView {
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

impl CommentsView {
    fn in_project(project: String) -> Self {
        let trashing = Trashing::in_project(&project);
        provide_context(trashing.clone());
        provide_context(thread::Threads::here(Some(trashing)));
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let chosen = Chosen::in_project(id.clone());
        let listed = Listed::new();
        let shown = Self {
            slug: StoredValue::new(project.clone()),
            chosen,
            listed,
            paging: Action::new_local(move |paged: &Paged| listed.page(chosen, *paged)),
            copies: crate::comments::view::copies_listed(&id),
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
        crate::comments::view::read_into(&id, chosen.work);
        shown.tell_the_sections_to_show();

        shown
    }

    /// Tells the path which sections the work holds, so its step can offer each to narrow to.
    /// A section picked that the work turns out not to hold is let go, and the whole work shown.
    /// Once the view is left, the path is told there are none.
    fn tell_the_sections_to_show(self) {
        let to_show = expect_context::<SectionsToShow>();
        let whole_work = crate::writing::section_shown::showing_the_whole_work();
        let (work, section) = (self.chosen.work, self.chosen.section);

        Effect::new(move |_| {
            work.with(|work| {
                let Some(work) = work else {
                    return;
                };
                to_show.tell(crate::comments::view::choices_in(work));
                let held = section
                    .get()
                    .is_none_or(|section| work.sections.iter().any(|one| one.section == section));
                if !held {
                    whole_work();
                }
            });
        });
        on_cleanup(move || to_show.forget());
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

    /// Takes in what is heard about the work's comments: what went is dropped, what changed is asked for,
    /// and all that is shown is asked again whenever something was missed.
    fn follow_what_is_heard(self) {
        let followed = expect_context::<FollowedComments>();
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

        blocks::page_within(PageFrame {
            style_class: "comments-view",
            heading: speech::said("view-comments"),
            lead: None,
            tabs: (),
            content: (
                html::div()
                    .class("comments-view-bar")
                    .child((self.showing(), self.narrowing())),
                move || self.listed.nothing().then(|| self.none_here()),
                move || self.given_since(),
                html::section()
                    .class("card listed comments-list")
                    .class(("empty-list", move || !any_listed.get()))
                    .child(For(ForProps::builder()
                        .each(move || self.listed.pieces.get())
                        .key(Clone::clone)
                        .children(move |piece| ListedPiece::of(piece, self).view())
                        .build())),
                move || self.listed.more.get().then(|| self.show_more()),
            ),
        })
    }

    /// The choice of what is shown: what is pending, with how many are, what is done, or all of it.
    fn showing(self) -> impl IntoView {
        let showing = self.chosen.showing;
        let pending = self.pending;
        let choice = move |shown: Showing, said: &'static str| {
            crate::shared::components::button_group::group_button(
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
            .child(crate::shared::components::button_group::button_group(
                speech::said("comments-showing"),
                (
                    choice(Showing::Pending, "comments-filter-pending"),
                    choice(Showing::Done, "comments-filter-done"),
                    choice(Showing::All, "comments-filter-all"),
                ),
            ))
    }

    /// What narrows what is shown, to what it is about, who sees it and who gave it, and the order it is shown in.
    fn narrowing(self) -> impl IntoView {
        let newest_first = self.chosen.newest_first;

        html::div().class("narrowing").child((
            pickers::about_picker(self.chosen.narrowed, self.copies),
            crate::comments::seen_by::picker(self.chosen.seen_by, false),
            pickers::giver_picker(self.chosen.by, self.givers),
            html::button()
                .r#type("button")
                .class("ordering")
                .on(ev::click, move |_| {
                    newest_first.update(|newest| *newest = !*newest)
                })
                .child(move || {
                    speech::say(if newest_first.get() {
                        "comments-newest-first"
                    } else {
                        "comments-oldest-first"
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
            html::button()
                .r#type("button")
                .class("given-since")
                .on(ev::click, move |_| self.ask(Paged::Afresh))
                .child(speech::say_with(
                    "comments-given-since",
                    &[("count", given.into())],
                ))
        })
    }

    fn show_more(self) -> impl IntoView {
        html::button()
            .r#type("button")
            .class("show-more")
            .disabled(move || self.asking())
            .on(ev::click, move |_| self.ask(Paged::More))
            .child(speech::said("comments-show-more"))
    }
}

/// The sections of the work to narrow to, in reading order, each as deep as it is nested.
fn choices_in(work: &WorkOutline) -> Vec<Choice> {
    work.sections
        .iter()
        .map(|outlined| Choice {
            section: outlined.section.clone(),
            title: match outlined.title.trim() {
                "" => speech::say("heading-untitled"),
                _ => outlined.title.clone(),
            },
            depth: usize::from(outlined.depth),
        })
        .collect()
}

/// What the view says when it shows nothing: none given at all yet, and how to get some; or nothing left to do; or nothing done yet.
fn none_here(showing: Showing, none_at_all: bool, project: &str) -> AnyView {
    if none_at_all {
        return html::div()
            .class("nothing-yet")
            .child((
                html::p().child(speech::said("comments-none-yet")),
                html::a()
                    .href(route::reading(project))
                    .child(speech::said("comments-to-reading")),
            ))
            .into_any();
    }

    match showing {
        Showing::Pending | Showing::All => html::p()
            .class("nothing-yet")
            .child(speech::said("comments-none-not-done"))
            .into_any(),
        Showing::Done => html::p()
            .class("nothing-yet")
            .child(speech::said("comments-none-done"))
            .into_any(),
    }
}
