use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::shared::components::toasts::Answer;
use crate::shared::networking::working_copy::Landed;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::history::{Step, Walking};
use crate::writing::structure::Structure;

/// Where a scene sits in the work: in a section, behind a scene or first in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub section: SectionId,
    pub after: Option<SceneId>,
}

/// A scene put from one place in the work to another, as the history keeps it.
/// No place means outside the work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneMove {
    scene: SceneId,
    from: Option<Place>,
    to: Option<Place>,
}

impl SceneMove {
    /// The move of a scene from where it sits now to another place.
    pub fn to(structure: Structure, scene: SceneId, to: Option<Place>) -> Self {
        let from = untrack(|| crate::writing::scene_moves::place_of(structure, &scene));

        Self { scene, from, to }
    }

    pub fn scene(&self) -> &SceneId {
        &self.scene
    }

    /// Whether the scene sits where the move, walked that way, finds it: in the section it left or went to,
    /// or outside the work.
    pub fn sits_as_left(&self, structure: Structure, walking: Walking) -> bool {
        structure.section_holding(&self.scene).as_ref()
            == self.ends(walking).0.map(|now| &now.section)
    }

    /// Puts the scene where the move, walked that way, takes it.
    pub fn walked(&self, desk: WritingDesk, walking: Walking) -> Landed {
        crate::writing::scene_moves::put(desk, &self.scene, self.ends(walking).1)
    }

    /// Where the scene sits before the move is walked that way, and where it goes.
    fn ends(&self, walking: Walking) -> (Option<&Place>, Option<&Place>) {
        match walking {
            Walking::Back => (self.to.as_ref(), self.from.as_ref()),
            Walking::Forth => (self.from.as_ref(), self.to.as_ref()),
        }
    }
}

/// Where a scene sits in the work now, or nothing when it is outside the work.
fn place_of(structure: Structure, scene: &SceneId) -> Option<Place> {
    let section = structure.section_holding(scene)?;
    let scenes = structure.scenes_of(&section);
    let after = scenes
        .iter()
        .position(|held| held == scene)
        .and_then(|at| at.checked_sub(1))
        .map(|before| scenes[before].clone());

    Some(Place { section, after })
}

/// Puts the scenes where they go, in order, and keeps that as one step once all of them landed.
pub fn moved(desk: WritingDesk, moves: Vec<SceneMove>) {
    if moves.is_empty() {
        return;
    }
    let landed: Vec<Landed> = moves
        .iter()
        .map(|each| crate::writing::scene_moves::put(desk, &each.scene, each.to.as_ref()))
        .collect();

    task::spawn_local(async move {
        for landing in landed {
            if let Err(failure) = landing.await {
                return desk.structure.refused(failure);
            }
        }
        desk.history.took(Step::Moved(moves));
    });
}

fn put(desk: WritingDesk, scene: &SceneId, to: Option<&Place>) -> Landed {
    match to {
        Some(place) => {
            desk.structure
                .brought_back(scene.clone(), place.section.clone(), place.after.clone())
        }
        None => {
            desk.loose.include(vec![scene.clone()]);
            desk.structure.taken_out(scene.clone())
        }
    }
}

/// Puts the scenes back where they were, or where they went again, if each still sits where the step left it
/// and its place is still there. Returns whether it did.
pub fn walk(desk: WritingDesk, moves: &[SceneMove], walking: Walking) -> bool {
    if !untrack(|| crate::writing::scene_moves::fits(desk.structure, moves, walking)) {
        return false;
    }
    let landed: Vec<Landed> = moves
        .iter()
        .map(|each| crate::writing::scene_moves::put(desk, &each.scene, each.ends(walking).1))
        .collect();
    let in_sight = moves
        .iter()
        .find(|each| each.ends(walking).1.is_some())
        .map(|each| each.scene.clone());

    task::spawn_local(async move {
        for landing in landed {
            if let Err(failure) = landing.await {
                return desk.structure.refused(failure);
            }
        }
        if let Some(scene) = in_sight {
            crate::writing::history::bring_into_sight(&scene, desk);
        }
    });

    true
}

/// Whether each scene sits where the step left it, and the place it goes is still there:
/// its section, and the scene it goes behind, unless that one goes there first.
fn fits(structure: Structure, moves: &[SceneMove], walking: Walking) -> bool {
    let mut gone_first: Vec<&SceneId> = Vec::new();

    moves.iter().all(|each| {
        let (now, going) = each.ends(walking);
        let sits = structure.section_holding(&each.scene).as_ref() == now.map(|now| &now.section);
        let place_kept = going.is_none_or(|going| {
            structure.title_of(&going.section).is_some()
                && going.after.as_ref().is_none_or(|after| {
                    gone_first.contains(&after)
                        || structure.section_holding(after).as_ref() == Some(&going.section)
                })
        });
        gone_first.push(&each.scene);

        sits && place_kept
    })
}

/// Tells that the scenes were moved back or again, with the answer that walks it the other way.
pub fn tell_walked(desk: WritingDesk, moves: &[SceneMove], walking: Walking) {
    let (told, answer, back) = match walking {
        Walking::Back => ("undone-moved", "toast-redo", Walking::Forth),
        Walking::Forth => ("redone-moved", "toast-undo", Walking::Back),
    };
    let named = crate::writing::scene_moves::named(desk, moves);
    let again = Answer {
        label: Arc::new(move || speech::say(answer)),
        chosen: Arc::new(move || crate::writing::history::walk(desk, back)),
    };

    desk.toasts.tell_answerable(
        Arc::new(move || crate::writing::scene_moves::said(told, &named)),
        vec![again],
    );
}

/// Tells that a step was not walked, as a scene was moved since or its place is gone.
pub fn tell_unfit(desk: WritingDesk, moves: &[SceneMove], walking: Walking) {
    let told = match walking {
        Walking::Back => "undo-moved-since",
        Walking::Forth => "redo-moved-since",
    };
    let named = crate::writing::scene_moves::named(desk, moves);

    desk.toasts
        .tell(crate::writing::scene_moves::said(told, &named));
}

/// How many scenes moved, and the name of the one, if it was one and it has a name.
struct Named {
    count: usize,
    name: String,
}

fn named(desk: WritingDesk, moves: &[SceneMove]) -> Named {
    let name = match moves {
        [only] => untrack(|| desk.labels.of_scene(&only.scene))
            .shown
            .trim()
            .to_owned(),
        _ => String::new(),
    };

    Named {
        count: moves.len(),
        name,
    }
}

fn said(told: &str, named: &Named) -> String {
    let shape = match (named.count, named.name.as_str()) {
        (1, "") => "unnamed",
        (1, _) => "named",
        _ => "several",
    };

    speech::say_with(
        told,
        &[
            ("shape", shape.into()),
            ("scene", named.name.clone().into()),
            ("count", named.count.into()),
        ],
    )
}
