use std::collections::HashMap;

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::OutlinesError;

/// A section as the outline tells it: under which section it sits, its title, and the scenes attached to it.
/// A feature that does not read the titles leaves them out, so nothing the author wrote is kept where it is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldSection {
    pub section: String,
    pub parent: Option<String>,
    pub title: Option<String>,
    pub scenes: Vec<String>,
}

/// A section as it is kept: how deep it is nested rather than under which section, its title if the feature reads
/// titles, and the scenes attached to it in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinedSection {
    pub section: String,
    pub depth: u8,
    pub title: Option<String>,
    pub scenes: Vec<String>,
}

/// Each section with how deep it is nested, counted from its parent's depth.
/// The sections come in reading order, each after its parent.
/// A section whose parent is not among those before it is taken for one at the top.
pub fn nested(sections: &[ToldSection]) -> Vec<OutlinedSection> {
    let mut depths: HashMap<&str, u8> = HashMap::with_capacity(sections.len());

    sections
        .iter()
        .map(|told| {
            let depth = told
                .parent
                .as_deref()
                .and_then(|parent| depths.get(parent))
                .map_or(0, |above| above.saturating_add(1));
            depths.insert(&told.section, depth);

            OutlinedSection {
                section: told.section.clone(),
                depth,
                title: told.title.clone(),
                scenes: told.scenes.clone(),
            }
        })
        .collect()
}

/// What a feature keeps of the works' outlines, as it heard it from the outline, and how it is forgotten.
///
/// Each project's work is one row: its sections in reading order, and the version of the outline they were told at.
/// A version older than the one kept changes nothing, whatever the order the messages come in.
/// A forgotten outline's row is removed, and a tombstone is laid for it, so nothing heard of it later is kept again.
/// The tombstones are laid among the feature's own, of the kind `outline`.
/// Personal data: the section titles, only where the feature keeps them.
/// Cleaned up: each feature's listener of the outline forgets a work once its outline is discarded.
/// Each feature's tombstones chore forgets the old tombstones later.
#[async_trait]
pub trait KnownOutlines: Send + Sync {
    /// Keeps a work's sections, in reading order, as the outline told them at a version,
    /// unless a newer outline is kept already or the work's outline was forgotten.
    /// Returns whether they were kept.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &str,
        sections: &[OutlinedSection],
        version: Version,
    ) -> Result<bool, OutlinesError>;

    /// Forgets a work's outline, and lays a tombstone at the time it was discarded.
    /// A tombstone laid already keeps its time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), OutlinesError>;

    /// A work's sections in reading order, if its outline was heard and not forgotten.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn sections_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<Option<Vec<OutlinedSection>>, OutlinesError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(section: &str, parent: Option<&str>) -> ToldSection {
        ToldSection {
            section: section.to_owned(),
            parent: parent.map(str::to_owned),
            title: None,
            scenes: vec![format!("scene_in_{section}")],
        }
    }

    #[test]
    fn each_section_lies_one_deeper_than_its_parent_and_one_without_a_parent_known_at_the_top() {
        // given: a book, a chapter in it, a scene group in that, and one whose parent is not told
        let sections = [
            told("book", None),
            told("chapter", Some("book")),
            told("group", Some("chapter")),
            told("stray", Some("nowhere")),
        ];

        // when: they are nested
        let outlined = crate::nested(&sections);

        // then: each lies as deep as it is nested, with its scenes
        let depths: Vec<(&str, u8)> = outlined
            .iter()
            .map(|section| (section.section.as_str(), section.depth))
            .collect();
        assert_eq!(
            depths,
            [("book", 0), ("chapter", 1), ("group", 2), ("stray", 0)]
        );
        assert_eq!(outlined[1].scenes, ["scene_in_chapter"]);
    }
}
