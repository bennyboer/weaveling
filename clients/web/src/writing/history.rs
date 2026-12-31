use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use js_sys::Array;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlElement, ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::scenes::model::SceneId;
use crate::scenes::prose::SyncConnection;
use crate::shared::components::toasts::Answer;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::removals::Removing;
use crate::writing::scene_moves::SceneMove;
use crate::writing::section_steps::SectionStep;
use crate::writing::trashed::Trashing;
use crate::writing::viewport::SCENE_PLACE;
use crate::writing::walk::{Stop, Towards};

/// The most steps the history keeps. Once there are more, the oldest are forgotten.
const AT_MOST: usize = 200;

/// A step the author took in the book, which undo walks back and redo takes again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A change to the text of a scene, which the scene's own history walks back.
    Text(SceneId),
    /// Scenes put elsewhere in the book, or out of it or into it, in one act.
    Moved(Vec<SceneMove>),
    /// A section renamed in its heading, nested or lifted.
    Section(SectionStep),
    /// Scenes taken out and sections removed in one act.
    Removed(Removing),
    /// Scenes moved into the trash in one act.
    Trashed(Trashing),
}

/// The steps that may be undone, the last one taken last,
/// and the steps undone that may be taken again, the last one undone last.
#[derive(Debug, Default)]
struct Steps {
    undoable: Vec<Step>,
    redoable: Vec<Step>,
}

impl Steps {
    /// Keeps a new step. What was undone before can no longer be redone after it.
    /// Returns the step taken before it, if there was one.
    fn took(&mut self, step: Step) -> Option<Step> {
        let before = self.undoable.last().cloned();
        self.redoable.clear();
        self.undoable.push(step);
        if self.undoable.len() > AT_MOST {
            self.undoable.remove(0);
        }

        before
    }

    fn scenes(&self) -> HashSet<SceneId> {
        self.undoable
            .iter()
            .chain(&self.redoable)
            .filter_map(|step| match step {
                Step::Text(scene) => Some(scene.clone()),
                Step::Moved(_) | Step::Section(_) | Step::Removed(_) | Step::Trashed(_) => None,
            })
            .collect()
    }
}

/// Which way a step is walked: back by undoing it, or forth by redoing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walking {
    Back,
    Forth,
}

/// The author's own steps in the book open in this writing view, in the order they were taken.
/// It lives as long as the view is open, and is gone once the page is reloaded.
/// Each scene keeps the history of its own text. The connection keeps the scenes it holds steps of,
/// even once they are let go, so their steps can still be walked.
#[derive(Clone, Copy)]
pub struct History {
    steps: RwSignal<Steps>,
    connection: StoredValue<SyncConnection, LocalStorage>,
    waiting: StoredValue<VecDeque<Walking>>,
}

impl History {
    pub fn empty(connection: StoredValue<SyncConnection, LocalStorage>) -> Self {
        Self {
            steps: RwSignal::new(Steps::default()),
            connection,
            waiting: StoredValue::new(VecDeque::new()),
        }
    }

    /// Walks the steps asked for meanwhile, in their order, once the book has settled.
    pub fn follow_the_book(self, desk: WritingDesk) {
        Effect::new(move |_| {
            let waiting = self
                .waiting
                .try_with_value(|waiting| !waiting.is_empty())
                .unwrap_or(false);
            if desk.structure.settled() && waiting {
                _ = set_timeout(
                    move || crate::writing::history::walk_the_waiting(desk),
                    Duration::ZERO,
                );
            }
        });
    }

    /// The connection that keeps the scenes the history holds steps of.
    pub fn connection(self) -> StoredValue<SyncConnection, LocalStorage> {
        self.connection
    }

    /// Keeps a step the author took.
    /// A change to another scene's text right after begins a step of its own,
    /// so the history of the step before stops adding to it.
    pub fn took(self, step: Step) {
        let before = self
            .steps
            .try_update(|steps| steps.took(step.clone()))
            .flatten();
        if let Some(Step::Text(scene)) = before
            && step != Step::Text(scene.clone())
        {
            self.connection
                .with_value(|connection| connection.stop_capturing_in(scene.as_str()));
        }
        self.keep_scenes();
    }

    fn next(self, walking: Walking) -> Option<Step> {
        self.steps
            .try_update(|steps| match walking {
                Walking::Back => steps.undoable.pop(),
                Walking::Forth => steps.redoable.pop(),
            })
            .flatten()
    }

    /// Takes a step out of those that may be undone, the latest if it is there more than once.
    /// Tells whether it was there.
    fn took_out(self, step: &Step) -> bool {
        self.steps
            .try_update(|steps| {
                let at = steps.undoable.iter().rposition(|taken| taken == step)?;
                Some(steps.undoable.remove(at))
            })
            .flatten()
            .is_some()
    }

    /// Forgets a step that turned out not to fit after it was walked, either way.
    pub fn forget(self, step: &Step) {
        _ = self.steps.try_update(|steps| {
            steps.undoable.retain(|taken| taken != step);
            steps.redoable.retain(|undone| undone != step);
        });
    }

    fn walked(self, step: Step, walking: Walking) {
        _ = self.steps.try_update(|steps| match walking {
            Walking::Back => steps.redoable.push(step),
            Walking::Forth => steps.undoable.push(step),
        });
    }

    /// Whether there is a step to walk that way. It is followed as steps are taken and walked.
    pub fn may_walk(self, walking: Walking) -> bool {
        self.steps.with(|steps| match walking {
            Walking::Back => !steps.undoable.is_empty(),
            Walking::Forth => !steps.redoable.is_empty(),
        })
    }

    fn keep_scenes(self) {
        let scenes: Array = self
            .steps
            .try_with_untracked(Steps::scenes)
            .unwrap_or_default()
            .iter()
            .map(|scene| JsValue::from_str(scene.as_str()))
            .collect();
        _ = self
            .connection
            .try_with_value(|connection| connection.keep_only(scenes));
    }

    /// Walks a step in a scene that is let go, and brings the scene back into sight.
    fn walked_far(self, scene: &SceneId, walking: Walking, desk: WritingDesk) -> bool {
        let walked = self
            .connection
            .try_with_value(|connection| match walking {
                Walking::Back => connection.undo_in(scene.as_str()),
                Walking::Forth => connection.redo_in(scene.as_str()),
            })
            .unwrap_or(false);
        if walked {
            crate::writing::history::bring_into_sight(scene, desk);
        }

        walked
    }
}

/// Walks the author's last step back, or the last step undone forth again, and says so in a toast.
/// A step that no longer fits, as its scene is gone or was moved since, is dropped,
/// and the toast says that it was not walked.
/// While a change to the book is still on its way, it waits, and walks once the server answered,
/// so it is checked against the book as the server holds it, the steps asked for in their order.
pub fn walk(desk: WritingDesk, walking: Walking) {
    let history = desk.history;
    let behind_others = history
        .waiting
        .try_with_value(|waiting| !waiting.is_empty())
        .unwrap_or(false);
    if behind_others || !untrack(|| desk.structure.settled()) {
        history
            .waiting
            .update_value(|waiting| waiting.push_back(walking));
        return;
    }
    crate::writing::history::walk_now(desk, walking);
}

/// Walks the steps asked for while the book was not settled, in their order,
/// until one of them sends a change, whose answer the next one waits for.
fn walk_the_waiting(desk: WritingDesk) {
    while untrack(|| desk.structure.settled()) {
        let Some(walking) = desk
            .history
            .waiting
            .try_update_value(VecDeque::pop_front)
            .flatten()
        else {
            return;
        };
        crate::writing::history::walk_now(desk, walking);
    }
}

/// Leaves a heading the caret is in, so what is written there is saved first,
/// and the heading takes in a title the walk gives it.
fn walk_now(desk: WritingDesk, walking: Walking) {
    if let Some(heading) = document()
        .active_element()
        .and_then(|active| active.dyn_into::<HtmlElement>().ok())
        .filter(|active| active.matches(".heading-row .heading").unwrap_or(false))
    {
        _ = heading.blur();
    }
    let Some(step) = desk.history.next(walking) else {
        return;
    };
    crate::writing::history::walk_step(desk, step, walking);
}

/// Undoes a step wherever it stands among those that may be undone, as a toast about it asks.
/// One undone already, or no longer kept, is left as it is.
pub fn undo_step(desk: WritingDesk, step: Step) {
    if desk.history.took_out(&step) {
        crate::writing::history::walk_step(desk, step, Walking::Back);
    }
}

fn walk_step(desk: WritingDesk, step: Step, walking: Walking) {
    let history = desk.history;
    let walked = match &step {
        Step::Text(scene) => crate::writing::history::walked_text(desk, scene, walking),
        Step::Moved(moves) => crate::writing::history::walked_moves(desk, moves, walking),
        Step::Section(step) => crate::writing::section_steps::walk(desk, step, walking),
        Step::Removed(removing) => crate::writing::removals::walk(desk, removing, walking),
        Step::Trashed(trashing) => crate::writing::trashed::walk(desk, trashing, walking),
    };

    if walked {
        history.walked(step, walking);
    }
    history.keep_scenes();
}

fn walked_text(desk: WritingDesk, scene: &SceneId, walking: Walking) -> bool {
    let named = untrack(|| desk.labels.of_scene(scene))
        .shown
        .trim()
        .to_owned();
    let walked = desk
        .editors
        .with_editor(scene, |editor| match walking {
            Walking::Back => editor.undo_step(),
            Walking::Forth => editor.redo_step(),
        })
        .unwrap_or_else(|| desk.history.walked_far(scene, walking, desk));

    match walked {
        true => tell_walked(desk, walking, named),
        false => desk.toasts.tell(speech::say(match walking {
            Walking::Back => "undo-scene-gone",
            Walking::Forth => "redo-scene-gone",
        })),
    }

    walked
}

fn walked_moves(desk: WritingDesk, moves: &[SceneMove], walking: Walking) -> bool {
    let walked = crate::writing::scene_moves::walk(desk, moves, walking);
    match walked {
        true => crate::writing::scene_moves::tell_walked(desk, moves, walking),
        false => crate::writing::scene_moves::tell_unfit(desk, moves, walking),
    }

    walked
}

/// Scrolls a scene into sight, and puts the cursor at its end once it is drawn.
pub fn bring_into_sight(scene: &SceneId, desk: WritingDesk) {
    if let Ok(Some(place)) = document().query_selector(&format!("[{SCENE_PLACE}=\"{scene}\"]")) {
        let centred = ScrollIntoViewOptions::new();
        centred.set_block(ScrollLogicalPosition::Center);
        place.scroll_into_view_with_scroll_into_view_options(&centred);
    }
    desk.walk
        .arrive(&Stop::Scene(scene.clone()), Towards::Before);
}

fn tell_walked(desk: WritingDesk, walking: Walking, named: String) {
    let (told, told_unnamed, answer, back) = match walking {
        Walking::Back => (
            "undone-in-scene",
            "undone-in-scene-unnamed",
            "toast-redo",
            Walking::Forth,
        ),
        Walking::Forth => (
            "redone-in-scene",
            "redone-in-scene-unnamed",
            "toast-undo",
            Walking::Back,
        ),
    };
    let again = Answer {
        label: Arc::new(move || speech::say(answer)),
        chosen: Arc::new(move || crate::writing::history::walk(desk, back)),
    };

    desk.toasts.tell_answerable(
        Arc::new(move || match named.as_str() {
            "" => speech::say(told_unnamed),
            named => speech::say_with(told, &[("scene", named.into())]),
        }),
        vec![again],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_in(scene: &str) -> Step {
        Step::Text(SceneId::from(scene.to_owned()))
    }

    #[test]
    fn a_new_step_tells_the_one_before_and_drops_what_could_be_redone() {
        // given: two steps taken, the second undone
        let mut steps = Steps::default();
        steps.took(text_in("scene_a"));
        steps.took(text_in("scene_b"));
        let undone = steps.undoable.pop().unwrap();
        steps.redoable.push(undone);

        // when: a new step is taken
        let before = steps.took(text_in("scene_c"));

        // then: it tells the step before it
        assert_eq!(before, Some(text_in("scene_a")));
        // and: the step undone can no longer be redone
        assert_eq!(steps.redoable, Vec::new());
        assert_eq!(steps.undoable, vec![text_in("scene_a"), text_in("scene_c")]);
    }

    #[test]
    fn the_oldest_steps_are_forgotten_beyond_the_most_kept() {
        // given: as many steps as are kept
        let mut steps = Steps::default();
        for nth in 0..AT_MOST {
            steps.took(text_in(&format!("scene_{nth}")));
        }

        // when: one more is taken
        steps.took(text_in("scene_last"));

        // then: the oldest is forgotten
        assert_eq!(steps.undoable.len(), AT_MOST);
        assert_eq!(steps.undoable.first(), Some(&text_in("scene_1")));
        assert_eq!(steps.undoable.last(), Some(&text_in("scene_last")));
    }

    #[test]
    fn the_scenes_kept_are_those_of_every_step_either_way() {
        // given: a step that may be undone and one that may be redone
        let mut steps = Steps::default();
        steps.took(text_in("scene_a"));
        steps.took(text_in("scene_b"));
        let undone = steps.undoable.pop().unwrap();
        steps.redoable.push(undone);
        steps.took(text_in("scene_a"));
        steps.redoable.push(text_in("scene_c"));

        // when: the scenes are asked for
        let scenes = steps.scenes();

        // then: both ways count, each scene once
        assert_eq!(
            scenes,
            HashSet::from([
                SceneId::from("scene_a".to_owned()),
                SceneId::from("scene_c".to_owned()),
            ])
        );
    }
}
