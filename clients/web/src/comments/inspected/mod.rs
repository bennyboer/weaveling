/// What an inspector holds: the scene or section it looks at, and which comments it shows,
/// worked out without signals.
mod held;
/// A comment in an inspector.
mod piece;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::comments::column::Allowed;
use crate::comments::followed;
use crate::comments::followed::FollowedComments;
use crate::comments::inspected::held::Inspected;
use crate::comments::inspected::piece::InspectedPiece;
use crate::comments::live_work::LiveWorkComments;
use crate::comments::mentioning::Mentionable;
use crate::comments::model::{Comment, CommentId};
use crate::comments::piece_shown::SeenBy;
use crate::comments::service;
use crate::comments::thread;
use crate::comments::trashing::Trashing;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ListedReadingCopy;
use crate::readings::service as readings;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::speech;

/// The comments given on a scene, in the scene's inspector.
pub fn on_scene(scene: SceneId, project: String) -> impl IntoView {
    InspectedComments::on(Inspected::Scene(scene), project).view()
}

/// The comments given on a section itself, in the section's inspector.
pub fn on_section(section: SectionId, project: String) -> impl IntoView {
    InspectedComments::on(Inspected::Section(section), project).view()
}

/// The comments on what is inspected, in one list: those on the live work and those given in its copies,
/// each naming the copy it was given in and opening there, narrowed to those seen by whoever is chosen.
/// Only what is not done yet is counted and shown; what is done is put away, and shown again when asked for.
/// Built once, it asks for what was given and follows what is heard about it.
#[derive(Clone, Copy)]
struct InspectedComments {
    inspected: StoredValue<Inspected>,
    /// The project as the address names it.
    project: StoredValue<String>,
    given: RwSignal<Vec<Comment>>,
    copies: LocalResource<Vec<ListedReadingCopy>>,
    allowed: Allowed,
    showing_done: RwSignal<bool>,
    seen_by: RwSignal<Option<SeenBy>>,
    shown: Memo<Vec<Comment>>,
    not_done: Memo<usize>,
}

impl InspectedComments {
    fn on(inspected: Inspected, project: String) -> Self {
        let trashing = Trashing::in_project(&project);
        provide_context(trashing.clone());
        provide_context(thread::Threads::here(Some(trashing)));
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let given = RwSignal::new(Vec::<Comment>::new());
        let showing_done = RwSignal::new(false);
        let seen_by = RwSignal::new(None);
        let comments = Self {
            inspected: StoredValue::new(inspected),
            given,
            copies: LocalResource::new({
                let id = id.clone();

                move || {
                    let project = id.clone();

                    async move { readings::copies(&project).await.unwrap_or_default() }
                }
            }),
            allowed: Allowed::in_project(&project),
            project: StoredValue::new(project),
            showing_done,
            seen_by,
            shown: Memo::new(move |_| {
                let (showing_done, seen_by) = (showing_done.get(), seen_by.get());
                given.with(|given| {
                    crate::comments::inspected::held::shown_among(given, showing_done, seen_by)
                })
            }),
            not_done: Memo::new(move |_| {
                given.with(|given| given.iter().filter(|piece| !piece.done).count())
            }),
        };
        comments.follow_what_is_heard(&id);

        comments
    }

    /// Asks for what was given on what is inspected, at first and whenever something was missed,
    /// and takes in what is heard: what went is dropped, and what changed is asked for, kept where it is still on it.
    fn follow_what_is_heard(self, project: &ProjectId) {
        let asked = self
            .inspected
            .with_value(|inspected| inspected.asked(project));
        let (inspected, given) = (self.inspected, self.given);
        let followed = expect_context::<FollowedComments>();
        let live = use_context::<LiveWorkComments>();
        Effect::new(move |kept_before: Option<u32>| {
            let heard = followed.heard();
            let kept = live.map_or(0, LiveWorkComments::kept);
            if kept_before.is_none_or(|before| before != kept) || heard.missed {
                let asked = asked.clone();
                leptos::task::spawn_local(async move {
                    if let Ok(found) = service::submitted(&asked, None).await {
                        _ = given.try_set(found);
                    }
                });
                return kept;
            }
            given.update(|given| given.retain(|piece| !heard.is_gone(&piece.id)));
            let changed = heard.changed_on_the_work();
            if changed.is_empty() {
                return kept;
            }
            leptos::task::spawn_local(async move {
                if let Ok(found) = service::pieces(&changed).await {
                    let on_it = inspected.with_value(|inspected| {
                        found
                            .into_iter()
                            .filter(|piece| inspected.holds(piece))
                            .collect()
                    });
                    _ = given.try_update(|given| followed::taken_in(given, &changed, on_it, true));
                }
            });

            kept
        });
    }

    /// How many pieces given are done, which are put away unless asked for.
    fn done(self) -> usize {
        self.given.with(Vec::len) - self.not_done.get()
    }

    fn show_done_or_put_away(self) {
        self.showing_done.update(|showing| *showing = !*showing);
    }

    /// What is said where nothing is shown: that none was given on it, or none is left to do; nothing otherwise.
    fn empty_said(self) -> Option<&'static str> {
        match (
            self.given.with(Vec::is_empty),
            self.shown.with(Vec::is_empty),
        ) {
            (true, _) => Some(self.inspected.with_value(Inspected::none_yet)),
            (false, true) => Some("comments-none-not-done"),
            (false, false) => None,
        }
    }

    /// A piece marked done or not done takes the place of the one held.
    fn marked(self, marked: Comment) {
        _ = self.given.try_update(|given| {
            if let Some(held) = given.iter_mut().find(|piece| piece.id == marked.id) {
                *held = marked;
            }
        });
    }

    fn deleted(self, piece: &CommentId) {
        _ = self
            .given
            .try_update(|held| held.retain(|held| held.id != *piece));
    }

    fn view(self) -> impl IntoView {
        let shown = self.shown;
        let live = use_context::<LiveWorkComments>();
        let whole = self.inspected.with_value(Inspected::as_a_whole);

        html::section()
            .class("comments-on-scene")
            .attr("aria-label", speech::said("comments"))
            .child((
                html::div().class("comments-head").child((
                    html::h3().class("tally").child(move || {
                        speech::say_with(
                            "comments-given",
                            &[("count", self.not_done.get().to_string().into())],
                        )
                    }),
                    move || {
                        self.given
                            .with(|given| !given.is_empty())
                            .then(|| crate::comments::seen_by::picker(self.seen_by))
                    },
                    live.map(|live| beginning(live, whole.clone())),
                )),
                live.map(|live| live.in_the_inspector(whole.clone())),
                move || {
                    self.empty_said()
                        .map(|said| html::p().class("empty").child(speech::said(said)))
                },
                For(ForProps::builder()
                    .each(move || shown.get())
                    .key(|piece| piece.id.clone())
                    .children(move |piece| InspectedPiece::of(piece, self).view())
                    .build()),
                move || (self.done() > 0).then(|| self.showing_done()),
            ))
    }

    /// What shows what is done, with how many are, and puts it away again.
    fn showing_done(self) -> impl IntoView {
        let showing_done = self.showing_done;

        html::button()
            .r#type("button")
            .class("showing-done")
            .attr("aria-pressed", move || showing_done.get().to_string())
            .on(ev::click, move |_| self.show_done_or_put_away())
            .child(move || match showing_done.get() {
                true => speech::say("comments-hide-done"),
                false => speech::say_with(
                    "comments-show-done",
                    &[("count", self.done().to_string().into())],
                ),
            })
    }
}

/// What begins a comment on all of what is inspected, in the live work.
fn beginning(
    live: LiveWorkComments,
    whole: crate::comments::model::LiveWorkPlace,
) -> impl IntoView {
    let begun = whole.clone();

    html::button()
        .r#type("button")
        .class("beginning")
        .disabled(move || live.begun_on(&begun))
        .on(ev::click, move |_| live.begin(whole.clone(), String::new()))
        .child((
            crate::shared::components::icons::mark(crate::shared::components::icons::Icon::Plus),
            speech::said("comments-comment"),
        ))
}
