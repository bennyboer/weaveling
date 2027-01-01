use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;

use crate::outline::model::{Attachment, Outline, SectionId};
use crate::scenes::model::SceneId;
use crate::shared::components::toasts::Answer;
use crate::shared::networking::working_copy::Landed;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::history::{Step, Walking};
use crate::writing::scene_moves::SceneMove;
use crate::writing::structure::Structure;
use crate::writing::walk::Stop;

/// A section as it was when it was removed: where it sat, its title, the sections inside it
/// and what was attached to it. The server remembers it too and restores it by its id;
/// this is kept to tell whether the work still fits around it, and to name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    section: SectionId,
    title: String,
    under: Option<SectionId>,
    after: Option<SectionId>,
    children: Vec<SectionId>,
    attachments: Vec<Attachment>,
}

impl Removal {
    /// The section as it stands in the work, before it is removed there.
    fn of(work: &Outline, section: &SectionId) -> Option<Self> {
        let sections = &work.sections;
        let rank = sections.rank_of(section)?;

        Some(Self {
            section: section.clone(),
            title: sections.title_of(section)?.clone(),
            under: sections.parent_of(section).cloned(),
            after: rank
                .checked_sub(1)
                .map(|before| sections.siblings_of(section)[before].clone()),
            children: sections.children_of(section).to_vec(),
            attachments: sections.attachments_in(section).to_vec(),
        })
    }

    fn scenes(&self) -> Vec<SceneId> {
        crate::outline::model::scenes_in(&self.attachments)
    }
}

/// Scenes taken out of the work and sections removed in one act, as the history keeps it.
/// The sections are in the order they were removed, each as it was right before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removing {
    scenes: Vec<SceneMove>,
    sections: Vec<Removal>,
}

/// Takes the scenes out of the work, then removes the sections in the order given,
/// and keeps that as one step once the server took all of it.
pub fn remove(desk: WritingDesk, scenes: Vec<SceneId>, sections: Vec<SectionId>) {
    let Some(removing) = crate::writing::removals::removing(desk, scenes, sections) else {
        return;
    };
    let landed = crate::writing::removals::walked(desk, &removing, Walking::Forth);
    task::spawn_local(async move {
        if crate::writing::removals::all_landed(desk, landed).await {
            desk.history.took(Step::Removed(removing));
        }
    });
}

/// The act of taking the scenes out of the work and removing the sections in the order given,
/// each section as it stands once the scenes and the sections before it are gone.
pub fn removing(
    desk: WritingDesk,
    scenes: Vec<SceneId>,
    sections: Vec<SectionId>,
) -> Option<Removing> {
    let mut work = untrack(|| desk.structure.read(Outline::clone))?;
    let scenes: Vec<SceneMove> = scenes
        .into_iter()
        .map(|scene| SceneMove::to(desk.structure, scene, None))
        .collect();
    for each in &scenes {
        _ = work
            .sections
            .detach(&Attachment::Scene(each.scene().clone()));
    }
    let sections: Vec<Removal> = sections
        .iter()
        .filter_map(|section| {
            let removal = Removal::of(&work, section)?;
            _ = work.sections.remove(section);

            Some(removal)
        })
        .collect();

    Some(Removing { scenes, sections })
}

/// Whether every command was taken by the server. The first refusal is told.
pub async fn all_landed(desk: WritingDesk, landed: Vec<Landed>) -> bool {
    for landing in landed {
        if let Err(failure) = landing.await {
            desk.structure.refused(failure);
            return false;
        }
    }

    true
}

/// Sends the commands that walk the act: forth takes the scenes out and removes the sections,
/// back restores the sections, the last removed first, and puts the scenes back.
pub fn walked(desk: WritingDesk, removing: &Removing, walking: Walking) -> Vec<Landed> {
    match walking {
        Walking::Forth => {
            let out: Vec<SceneId> = removing.sections.iter().flat_map(Removal::scenes).collect();
            desk.loose.include(out);
            let mut landed: Vec<Landed> = removing
                .scenes
                .iter()
                .map(|each| each.walked(desk, walking))
                .collect();
            landed.extend(
                removing
                    .sections
                    .iter()
                    .map(|removal| desk.structure.removed(removal.section.clone())),
            );

            landed
        }
        Walking::Back => {
            let restored: Vec<Landed> = removing
                .sections
                .iter()
                .rev()
                .map(|removal| desk.structure.restored(removal.section.clone()))
                .collect();
            let put_back = removing
                .scenes
                .iter()
                .map(|each| each.walked(desk, walking));

            restored.into_iter().chain(put_back).collect()
        }
    }
}

/// Walks the act, if the work still is as it left it. Says so in a toast either way,
/// and returns whether it walked.
pub fn walk(desk: WritingDesk, removing: &Removing, walking: Walking) -> bool {
    if !untrack(|| crate::writing::removals::fits(desk.structure, removing, walking)) {
        desk.toasts.tell(speech::say(match walking {
            Walking::Back => "undo-removed-since",
            Walking::Forth => "redo-removed-since",
        }));
        return false;
    }
    let landed = crate::writing::removals::walked(desk, removing, walking);
    let first = removing
        .sections
        .last()
        .map(|removal| removal.section.clone());
    task::spawn_local(async move {
        if crate::writing::removals::all_landed(desk, landed).await
            && walking == Walking::Back
            && let Some(first) = first
        {
            desk.walk.arrive_when_drawn(Stop::Heading(first));
        }
    });
    crate::writing::removals::tell_walked(desk, removing, walking);

    true
}

/// Whether the work is as the act left it: walked back, none of the sections is there,
/// what they are put under, behind and around still is, and nothing that was attached to them
/// or taken out is in the work; walked forth, the sections are there and each scene sits where it was.
pub fn fits(structure: Structure, removing: &Removing, walking: Walking) -> bool {
    let scenes_sit = removing
        .scenes
        .iter()
        .all(|each| each.sits_as_left(structure, walking));
    let ours = |section: &SectionId| {
        removing
            .sections
            .iter()
            .any(|removal| &removal.section == section)
    };
    let held = |section: &SectionId| structure.title_of(section).is_some();

    scenes_sit
        && match walking {
            Walking::Forth => removing
                .sections
                .iter()
                .all(|removal| held(&removal.section)),
            Walking::Back => removing.sections.iter().all(|removal| {
                !held(&removal.section)
                    && removal
                        .under
                        .iter()
                        .chain(&removal.after)
                        .chain(&removal.children)
                        .all(|around| ours(around) || held(around))
                    && removal.attachments.iter().all(|attached| {
                        structure
                            .read(|work| !work.holds(attached))
                            .unwrap_or(false)
                    })
            }),
        }
}

fn tell_walked(desk: WritingDesk, removing: &Removing, walking: Walking) {
    let (told, answer, back) = match walking {
        Walking::Back => ("undone-removed", "toast-redo", Walking::Forth),
        Walking::Forth => ("redone-removed", "toast-undo", Walking::Back),
    };
    let (shape, named) = match (removing.sections.as_slice(), removing.scenes.is_empty()) {
        ([only], true) => (
            "named",
            match only.title.trim() {
                "" => speech::say("heading-untitled"),
                title => title.to_owned(),
            },
        ),
        (_, true) => ("sections", String::new()),
        _ => ("chosen", String::new()),
    };
    let count = removing.sections.len();
    let again = Answer {
        label: Arc::new(move || speech::say(answer)),
        chosen: Arc::new(move || crate::writing::history::walk(desk, back)),
    };

    desk.toasts.tell_answerable(
        Arc::new(move || {
            speech::say_with(
                told,
                &[
                    ("shape", shape.into()),
                    ("section", named.clone().into()),
                    ("count", count.into()),
                ],
            )
        }),
        vec![again],
    );
}
