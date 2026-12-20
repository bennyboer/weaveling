use std::collections::HashMap;

use crate::outline::model::{Outline, SectionId};
use crate::scenes::model::SceneId;

pub struct Placement {
    parent: Option<SectionId>,
    siblings: Vec<SectionId>,
}

pub fn placements(book: &Outline) -> HashMap<SectionId, Placement> {
    book.sections
        .reading_order()
        .into_iter()
        .map(|(_, section)| {
            (
                section.clone(),
                Placement {
                    parent: book.sections.parent_of(section).cloned(),
                    siblings: book.sections.siblings_of(section).to_vec(),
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
        .placed()
        .into_iter()
        .filter(|was| !after.sections.holds(&was.section))
        .map(|was| Removed {
            scenes: crate::outline::model::scenes_in(&was.attachments),
            section: was.section,
            title: was.title,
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
