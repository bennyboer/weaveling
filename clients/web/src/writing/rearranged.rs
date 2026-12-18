use std::collections::HashMap;

use crate::outline::model::{Outline, SectionId};
use crate::scenes::model::SceneId;

pub struct Placement {
    parent: Option<SectionId>,
    siblings: Vec<SectionId>,
}

pub fn placements(book: &Outline) -> HashMap<SectionId, Placement> {
    let read = book.in_reading_order();
    let mut under: HashMap<Option<SectionId>, Vec<SectionId>> = HashMap::new();
    for (_, section) in &read {
        under
            .entry(section.parent.clone())
            .or_default()
            .push(section.id.clone());
    }

    read.into_iter()
        .map(|(_, section)| {
            let siblings = under.get(&section.parent).cloned().unwrap_or_default();

            (
                section.id.clone(),
                Placement {
                    parent: section.parent.clone(),
                    siblings,
                },
            )
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub section: SectionId,
    pub title: String,
    pub scenes: Vec<SceneId>,
}

pub fn removed(before: &Outline, after: &Outline) -> Vec<Removed> {
    before
        .sections
        .iter()
        .filter(|was| after.sections.iter().all(|now| now.id != was.id))
        .map(|was| Removed {
            section: was.id.clone(),
            title: was.title.clone(),
            scenes: was.scenes(),
        })
        .collect()
}

pub fn rearranged(
    before: &HashMap<SectionId, Placement>,
    after: &HashMap<SectionId, Placement>,
) -> Vec<SectionId> {
    after
        .iter()
        .filter(|(id, now)| {
            let Some(was) = before.get(*id) else {
                return false;
            };
            if was.parent != now.parent {
                return true;
            }

            rank_among(id, &was.siblings, &now.siblings)
                != rank_among(id, &now.siblings, &was.siblings)
        })
        .map(|(id, _)| id.clone())
        .collect()
}

fn rank_among(id: &SectionId, these: &[SectionId], kept_in: &[SectionId]) -> Option<usize> {
    these
        .iter()
        .filter(|sibling| kept_in.contains(sibling))
        .position(|sibling| sibling == id)
}
