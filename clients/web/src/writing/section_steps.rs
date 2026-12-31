use std::sync::Arc;
use std::time::Duration;

use leptos::prelude::*;
use leptos::task;

use crate::outline::model::SectionId;
use crate::shared::components::toasts::Answer;
use crate::shared::networking::working_copy::Landed;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::history::{Step, Walking};
use crate::writing::structure::Structure;
use crate::writing::walk::{Stop, Towards};

/// A step taken on a section in the flow, as the history keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionStep {
    /// Added under `under`, behind `after`, holding nothing yet.
    Added {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    },
    /// Its title written anew in its heading.
    Renamed {
        section: SectionId,
        from: String,
        to: String,
    },
    /// Nested last inside `elder`, the sibling before it under `parent`.
    Nested {
        section: SectionId,
        parent: Option<SectionId>,
        elder: SectionId,
    },
    /// Lifted out of `parent`, where it sat behind `after`, taking the siblings that followed it
    /// along as its last children.
    Lifted {
        section: SectionId,
        parent: SectionId,
        after: Option<SectionId>,
        adopted: Vec<SectionId>,
    },
}

impl SectionStep {
    fn section(&self) -> &SectionId {
        match self {
            Self::Added { section, .. }
            | Self::Renamed { section, .. }
            | Self::Nested { section, .. }
            | Self::Lifted { section, .. } => section,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Added { .. } => "added",
            Self::Renamed { .. } => "renamed",
            Self::Nested { .. } => "nested",
            Self::Lifted { .. } => "lifted",
        }
    }
}

/// Where a section sits among its siblings: its parent, the sibling before it and those after it.
struct Sitting {
    parent: Option<SectionId>,
    before: Option<SectionId>,
    after: Vec<SectionId>,
    children: Vec<SectionId>,
}

fn sitting(structure: Structure, section: &SectionId) -> Option<Sitting> {
    structure
        .read(|book| {
            let rank = book.sections.rank_of(section)?;
            let siblings = book.sections.siblings_of(section);

            Some(Sitting {
                parent: book.sections.parent_of(section).cloned(),
                before: rank.checked_sub(1).map(|before| siblings[before].clone()),
                after: siblings[rank + 1..].to_vec(),
                children: book.sections.children_of(section).to_vec(),
            })
        })
        .flatten()
}

/// Nests a section last inside the sibling before it, and keeps that as a step once the server took it.
pub fn nest(section: SectionId, desk: WritingDesk) {
    if !untrack(|| desk.structure.can_nest(&section)) {
        return;
    }
    let Some(Sitting {
        parent,
        before: Some(elder),
        ..
    }) = untrack(|| crate::writing::section_steps::sitting(desk.structure, &section))
    else {
        return;
    };
    desk.walk.arrive_when_drawn(Stop::Heading(section.clone()));
    let landed = desk.structure.nested(section.clone());

    crate::writing::section_steps::kept_once_landed(
        desk,
        vec![landed],
        SectionStep::Nested {
            section,
            parent,
            elder,
        },
    );
}

/// Lifts a section out a level, and keeps that as a step once the server took it.
pub fn lift(section: SectionId, desk: WritingDesk) {
    if !untrack(|| desk.structure.can_lift(&section)) {
        return;
    }
    let Some(Sitting {
        parent: Some(parent),
        before,
        after,
        ..
    }) = untrack(|| crate::writing::section_steps::sitting(desk.structure, &section))
    else {
        return;
    };
    desk.walk.arrive_when_drawn(Stop::Heading(section.clone()));
    let landed = desk.structure.lifted(section.clone());

    crate::writing::section_steps::kept_once_landed(
        desk,
        vec![landed],
        SectionStep::Lifted {
            section,
            parent,
            after: before,
            adopted: after,
        },
    );
}

/// Saves a title written anew in a heading, and keeps that as a step at once, as it is shown at once.
pub fn renamed(section: SectionId, from: String, to: String, desk: WritingDesk) {
    desk.structure.retitle(section.clone(), to.clone());
    desk.history
        .took(Step::Section(SectionStep::Renamed { section, from, to }));
}

fn kept_once_landed(desk: WritingDesk, landed: Vec<Landed>, step: SectionStep) {
    task::spawn_local(async move {
        if crate::writing::section_steps::all_landed(desk, landed).await {
            desk.history.took(Step::Section(step));
        }
    });
}

async fn all_landed(desk: WritingDesk, landed: Vec<Landed>) -> bool {
    for landing in landed {
        if let Err(failure) = landing.await {
            desk.structure.refused(failure);
            return false;
        }
    }

    true
}

/// Walks a step on a section, if the section still sits as the step left it.
/// Says so in a toast either way, and returns whether it walked.
pub fn walk(desk: WritingDesk, step: &SectionStep, walking: Walking) -> bool {
    if let SectionStep::Added { under, after, .. } = step
        && walking == Walking::Forth
    {
        return crate::writing::section_steps::added_again(desk, step, under, after);
    }
    let Some(sits) =
        untrack(|| crate::writing::section_steps::sitting(desk.structure, step.section()))
    else {
        crate::writing::section_steps::tell_gone(desk, walking);
        return false;
    };
    if !untrack(|| crate::writing::section_steps::fits(desk.structure, step, &sits, walking)) {
        crate::writing::section_steps::tell_unfit(desk, step, walking);
        return false;
    }
    let landed = crate::writing::section_steps::walked(desk, step, walking);
    task::spawn_local(async move {
        crate::writing::section_steps::all_landed(desk, landed).await;
    });
    crate::writing::section_steps::tell_walked(desk, step, walking);

    true
}

/// Brings a section added and taken back again with its id, if what it goes under and behind
/// is still there and it is not. Says so in a toast once it is back, and returns whether it walked.
fn added_again(
    desk: WritingDesk,
    step: &SectionStep,
    under: &Option<SectionId>,
    after: &Option<SectionId>,
) -> bool {
    let held = |around: &SectionId| desk.structure.title_of(around).is_some();
    let fits = untrack(|| !held(step.section()) && under.iter().chain(after).all(held));
    if !fits {
        desk.toasts.tell(speech::say("redo-added-since"));
        return false;
    }
    let landed = crate::writing::section_steps::walked(desk, step, Walking::Forth);
    let step = step.clone();
    task::spawn_local(async move {
        if crate::writing::section_steps::all_landed(desk, landed).await {
            crate::writing::section_steps::tell_walked(desk, &step, Walking::Forth);
        }
    });

    true
}

/// Whether the section sits as the step left it, walked that way.
fn fits(structure: Structure, step: &SectionStep, sits: &Sitting, walking: Walking) -> bool {
    match (step, walking) {
        (
            SectionStep::Added {
                section,
                under,
                after,
            },
            Walking::Back,
        ) => {
            &sits.parent == under
                && &sits.before == after
                && sits.children.is_empty()
                && structure
                    .read(|book| book.sections.attachments_in(section).is_empty())
                    .unwrap_or(false)
        }
        (SectionStep::Added { .. }, Walking::Forth) => false,
        (SectionStep::Renamed { section, to, .. }, Walking::Back)
        | (
            SectionStep::Renamed {
                section, from: to, ..
            },
            Walking::Forth,
        ) => structure.title_of(section).as_ref() == Some(to),
        (SectionStep::Nested { elder, .. }, Walking::Back) => {
            sits.parent.as_ref() == Some(elder) && sits.after.is_empty()
        }
        (SectionStep::Nested { parent, elder, .. }, Walking::Forth) => {
            &sits.parent == parent && sits.before.as_ref() == Some(elder)
        }
        (
            SectionStep::Lifted {
                parent, adopted, ..
            },
            Walking::Back,
        ) => {
            sits.parent == structure.parent_of(parent)
                && sits.before.as_ref() == Some(parent)
                && sits.children.ends_with(adopted)
        }
        (
            SectionStep::Lifted {
                parent,
                after,
                adopted,
                ..
            },
            Walking::Forth,
        ) => {
            sits.parent.as_ref() == Some(parent) && &sits.before == after && &sits.after == adopted
        }
    }
}

/// Sends the commands that walk the step, and brings its heading into sight.
fn walked(desk: WritingDesk, step: &SectionStep, walking: Walking) -> Vec<Landed> {
    let section = step.section().clone();
    let landed = match (step, walking) {
        (SectionStep::Added { .. }, Walking::Back) => {
            return vec![desk.structure.removed(section)];
        }
        (SectionStep::Added { .. }, Walking::Forth) => {
            vec![desk.structure.restored(section.clone())]
        }
        (SectionStep::Renamed { from, .. }, Walking::Back)
        | (SectionStep::Renamed { to: from, .. }, Walking::Forth) => {
            desk.structure.retitle(section.clone(), from.clone());
            crate::writing::section_steps::arrive_once_shown(desk, section);
            return Vec::new();
        }
        (SectionStep::Nested { .. }, Walking::Back)
        | (SectionStep::Lifted { .. }, Walking::Forth) => {
            vec![desk.structure.lifted(section.clone())]
        }
        (SectionStep::Nested { .. }, Walking::Forth) => {
            vec![desk.structure.nested(section.clone())]
        }
        (
            SectionStep::Lifted {
                parent,
                after,
                adopted,
                ..
            },
            Walking::Back,
        ) => {
            let mut behind = section.clone();
            let mut landed =
                vec![
                    desk.structure
                        .placed(section.clone(), Some(parent.clone()), after.clone()),
                ];
            for each in adopted {
                landed.push(desk.structure.placed(
                    each.clone(),
                    Some(parent.clone()),
                    Some(behind.clone()),
                ));
                behind = each.clone();
            }

            landed
        }
    };
    desk.walk.arrive_when_drawn(Stop::Heading(section));

    landed
}

/// Puts the caret at the end of a heading once its title, given back, is shown.
fn arrive_once_shown(desk: WritingDesk, section: SectionId) {
    _ = set_timeout(
        move || _ = desk.walk.arrive(&Stop::Heading(section), Towards::Before),
        Duration::ZERO,
    );
}

fn named(desk: WritingDesk, step: &SectionStep, walking: Walking) -> String {
    let title = match (step, walking) {
        (SectionStep::Renamed { from, .. }, Walking::Back) => from.clone(),
        (SectionStep::Renamed { to, .. }, Walking::Forth) => to.clone(),
        _ => untrack(|| desk.structure.title_of(step.section())).unwrap_or_default(),
    };

    match title.trim() {
        "" => speech::say("heading-untitled"),
        title => title.to_owned(),
    }
}

fn said(told: &str, kind: &str, named: &str) -> String {
    speech::say_with(
        told,
        &[("kind", kind.into()), ("section", named.to_owned().into())],
    )
}

fn tell_walked(desk: WritingDesk, step: &SectionStep, walking: Walking) {
    let (told, answer, back) = match walking {
        Walking::Back => ("undone-section", "toast-redo", Walking::Forth),
        Walking::Forth => ("redone-section", "toast-undo", Walking::Back),
    };
    let kind = step.kind();
    let named = crate::writing::section_steps::named(desk, step, walking);
    let again = Answer {
        label: Arc::new(move || speech::say(answer)),
        chosen: Arc::new(move || crate::writing::history::walk(desk, back)),
    };

    desk.toasts.tell_answerable(
        Arc::new(move || crate::writing::section_steps::said(told, kind, &named)),
        vec![again],
    );
}

fn tell_unfit(desk: WritingDesk, step: &SectionStep, walking: Walking) {
    let told = match walking {
        Walking::Back => "undo-section-since",
        Walking::Forth => "redo-section-since",
    };
    let kind = match step {
        SectionStep::Added { section, .. }
            if untrack(|| {
                desk.structure
                    .read(|book| {
                        !book.sections.children_of(section).is_empty()
                            || !book.sections.attachments_in(section).is_empty()
                    })
                    .unwrap_or(false)
            }) =>
        {
            "filled"
        }
        _ => step.kind(),
    };
    let named = untrack(|| desk.structure.title_of(step.section()))
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| speech::say("heading-untitled"));

    desk.toasts
        .tell(crate::writing::section_steps::said(told, kind, &named));
}

fn tell_gone(desk: WritingDesk, walking: Walking) {
    desk.toasts.tell(speech::say(match walking {
        Walking::Back => "undo-section-gone",
        Walking::Forth => "redo-section-gone",
    }));
}
