use std::collections::HashSet;
use std::sync::Arc;

use leptos::prelude::*;

use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::shared::components::toasts::Answer;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::editors::Editors;
use crate::writing::viewport::Viewport;

/// The most steps the history keeps. Once there are more, the oldest are forgotten.
const AT_MOST: usize = 200;

/// A step the author took in the book, which undo walks back and redo takes again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A change to the text of a scene, which the scene's own editor walks back.
    Text(SceneId),
}

impl Step {
    fn scene(&self) -> &SceneId {
        match self {
            Self::Text(scene) => scene,
        }
    }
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
            .map(|step| step.scene().clone())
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
/// The scenes it holds steps of are kept drawn, as each editor keeps the history of its own text.
#[derive(Clone, Copy)]
pub struct History {
    steps: StoredValue<Steps>,
    editors: Editors,
    viewport: Viewport,
}

impl History {
    pub fn empty(editors: Editors, viewport: Viewport) -> Self {
        Self {
            steps: StoredValue::new(Steps::default()),
            editors,
            viewport,
        }
    }

    /// Keeps a step the author took.
    /// A change to another scene's text right after begins a step of its own,
    /// so the editor of the step before stops adding to it.
    pub fn took(self, step: Step) {
        let before = self
            .steps
            .try_update_value(|steps| steps.took(step.clone()))
            .flatten();
        if let Some(Step::Text(scene)) = before
            && step.scene() != &scene
        {
            self.editors
                .with_editor(&scene, ProseEditor::stop_capturing);
        }
        self.keep_drawn();
    }

    fn next(self, walking: Walking) -> Option<Step> {
        self.steps
            .try_update_value(|steps| match walking {
                Walking::Back => steps.undoable.pop(),
                Walking::Forth => steps.redoable.pop(),
            })
            .flatten()
    }

    fn walked(self, step: Step, walking: Walking) {
        _ = self.steps.try_update_value(|steps| match walking {
            Walking::Back => steps.redoable.push(step),
            Walking::Forth => steps.undoable.push(step),
        });
    }

    fn keep_drawn(self) {
        let scenes = self.steps.try_with_value(Steps::scenes).unwrap_or_default();
        self.viewport.keep_drawn(scenes);
    }
}

/// Walks the author's last step back, or the last step undone forth again, and says so in a toast.
/// A step whose scene is gone meanwhile is dropped, and the toast says that it was not walked.
pub fn walk(desk: WritingDesk, walking: Walking) {
    let history = desk.history;
    let Some(step) = history.next(walking) else {
        return;
    };
    let Step::Text(scene) = &step;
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
        .unwrap_or(false);

    if walked {
        history.walked(step, walking);
        tell_walked(desk, walking, named);
    } else {
        desk.toasts.tell(speech::say(match walking {
            Walking::Back => "undo-scene-gone",
            Walking::Forth => "redo-scene-gone",
        }));
    }
    history.keep_drawn();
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
