/// What an inspector holds: the scene or section it looks at, and which pieces of feedback it shows,
/// worked out without signals.
mod held;
/// A piece of feedback in an inspector.
mod piece;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column::Allowed;
use crate::feedback::followed;
use crate::feedback::followed::FollowedFeedback;
use crate::feedback::inspected::held::Inspected;
use crate::feedback::inspected::piece::InspectedPiece;
use crate::feedback::mentioning::Mentionable;
use crate::feedback::model::{Feedback, FeedbackId};
use crate::feedback::service;
use crate::feedback::thread;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service as readings;
use crate::readings::switcher;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::speech;

/// The feedback given on a scene, in the scene's inspector.
pub fn on_scene(scene: SceneId, project: String) -> impl IntoView {
    InspectedFeedback::on(Inspected::Scene(scene), project).view()
}

/// The feedback given on a section itself, in the section's inspector.
pub fn on_section(section: SectionId, project: String) -> impl IntoView {
    InspectedFeedback::on(Inspected::Section(section), project).view()
}

/// The feedback given on what is inspected: grouped by the copy it was given in, each copy named with its times,
/// each piece shown as it was given, marked done there by whoever may write, and opened in its copy.
/// Only what is not done yet is counted and shown; what is done is put away, and shown again when asked for.
/// Built once, it asks for what was given and follows what is heard about it.
#[derive(Clone, Copy)]
struct InspectedFeedback {
    inspected: StoredValue<Inspected>,
    /// The project as the address names it.
    project: StoredValue<String>,
    given: RwSignal<Vec<Feedback>>,
    copies: LocalResource<Vec<ListedReadingCopy>>,
    allowed: Allowed,
    showing_done: RwSignal<bool>,
    shown: Memo<Vec<Feedback>>,
    not_done: Memo<usize>,
}

impl InspectedFeedback {
    fn on(inspected: Inspected, project: String) -> Self {
        provide_context(thread::Threads::here());
        let id = route::project_id(&project);
        Mentionable::provided_for(&id, None);
        let given = RwSignal::new(Vec::<Feedback>::new());
        let showing_done = RwSignal::new(false);
        let feedback = Self {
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
            shown: Memo::new(move |_| {
                let showing_done = showing_done.get();
                given.with(|given| {
                    crate::feedback::inspected::held::shown_among(given, showing_done)
                })
            }),
            not_done: Memo::new(move |_| {
                given.with(|given| given.iter().filter(|piece| !piece.done).count())
            }),
        };
        feedback.follow_what_is_heard(&id);

        feedback
    }

    /// Asks for what was given on what is inspected, at first and whenever something was missed,
    /// and takes in what is heard: what went is dropped, and what changed is asked for, kept where it is still on it.
    fn follow_what_is_heard(self, project: &ProjectId) {
        let asked = self
            .inspected
            .with_value(|inspected| inspected.asked(project));
        let (inspected, given) = (self.inspected, self.given);
        let followed = expect_context::<FollowedFeedback>();
        Effect::new(move |heard_before: Option<()>| {
            let heard = followed.heard();
            if heard_before.is_none() || heard.missed {
                let asked = asked.clone();
                leptos::task::spawn_local(async move {
                    if let Ok(found) = service::submitted(&asked, None).await {
                        _ = given.try_set(found);
                    }
                });
                return;
            }
            given.update(|given| given.retain(|piece| !heard.is_gone(&piece.id)));
            let changed = heard.changed_on_the_work();
            if changed.is_empty() {
                return;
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
            (false, true) => Some("feedback-none-not-done"),
            (false, false) => None,
        }
    }

    /// A piece marked done or not done takes the place of the one held.
    fn marked(self, marked: Feedback) {
        _ = self.given.try_update(|given| {
            if let Some(held) = given.iter_mut().find(|piece| piece.id == marked.id) {
                *held = marked;
            }
        });
    }

    fn deleted(self, piece: &FeedbackId) {
        _ = self
            .given
            .try_update(|held| held.retain(|held| held.id != *piece));
    }

    fn view(self) -> impl IntoView {
        let shown = self.shown;
        let in_reading_copies = Memo::new(move |_| {
            shown.with(|shown| crate::feedback::inspected::held::reading_copies_of(shown))
        });

        html::section()
            .class("feedback-on-scene")
            .attr("aria-label", speech::said("feedback"))
            .child((
                html::h3().class("tally").child(move || {
                    speech::say_with(
                        "feedback-given",
                        &[("count", self.not_done.get().to_string().into())],
                    )
                }),
                move || {
                    self.empty_said()
                        .map(|said| html::p().class("empty").child(speech::said(said)))
                },
                For(ForProps::builder()
                    .each(move || in_reading_copies.get())
                    .key(Clone::clone)
                    .children(move |reading_copy| in_reading_copy(self, reading_copy))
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
                true => speech::say("feedback-hide-done"),
                false => speech::say_with(
                    "feedback-show-done",
                    &[("count", self.done().to_string().into())],
                ),
            })
    }
}

/// The feedback given in one copy, under the copy's name and times.
fn in_reading_copy(feedback: InspectedFeedback, reading_copy: ReadingCopyId) -> impl IntoView {
    let reading_copy = StoredValue::new(reading_copy);
    let listed = Memo::new(move |_| {
        feedback.copies.get().and_then(|copies| {
            reading_copy.with_value(|reading_copy| {
                copies
                    .iter()
                    .find(|listed| listed.id == *reading_copy)
                    .cloned()
            })
        })
    });
    let theirs = Memo::new(move |_| {
        feedback.shown.with(|shown| {
            reading_copy.with_value(|reading_copy| {
                crate::feedback::inspected::held::given_in(shown, reading_copy)
            })
        })
    });

    html::section()
        .class("copy-group")
        .attr("aria-label", move || {
            listed.get().map(|listed| listed.name).unwrap_or_default()
        })
        .child((
            html::div().class("copy-head").child((
                html::b().child(move || listed.get().map(|listed| listed.name)),
                html::span().child(move || listed.get().map(|listed| switcher::copy_line(&listed))),
            )),
            For(ForProps::builder()
                .each(move || theirs.get())
                .key(Clone::clone)
                .children(move |piece| InspectedPiece::of(piece, feedback).view())
                .build()),
        ))
}
