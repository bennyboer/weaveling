use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess};
use accounts_support::InMemoryAccountPeople;
use async_trait::async_trait;
use authorizing::AllowingEverything;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, InMemoryEventStore};
use guests_support::InMemoryGuestAccess;
use limits::InMemoryThrottles;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transaction};

use crate::catalog::{
    CatalogError, KnownSceneTexts, KnownWorks, OutlinedSection, ReadingCopyCatalog,
    ReadingCopyContents, ReadingCopySummary, WorkOutline,
};
use crate::contents::{Block, Contents, Part, Run};
use crate::error::ReadingsError;
use crate::following::NobodyFollows;
use crate::id::ReadingCopyId;
use crate::link::{ProjectLink, SceneLink, SectionLink};
use crate::readings::ReadingsCore;
use crate::{AccountParts, ReadingStores, Remembered};

/// No reading copies, as these cases are about the live work.
struct NoCopies;

#[async_trait]
impl ReadingCopyCatalog for NoCopies {
    async fn remember(
        &self,
        _transaction: &mut Transaction,
        _summary: &ReadingCopySummary,
    ) -> Result<(), CatalogError> {
        Ok(())
    }

    async fn forget(
        &self,
        _transaction: &mut Transaction,
        _copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        Ok(())
    }

    async fn copies_of(
        &self,
        _project: &ProjectLink,
    ) -> Result<Vec<ReadingCopySummary>, CatalogError> {
        Ok(vec![])
    }

    async fn ids_after(
        &self,
        _after: Option<ReadingCopyId>,
        _at_most: usize,
    ) -> Result<Vec<ReadingCopyId>, CatalogError> {
        Ok(vec![])
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(0)
    }

    async fn made_by(&self, _account: &AccountId) -> Result<Vec<ReadingCopyId>, CatalogError> {
        Ok(vec![])
    }

    async fn due_for_deletion(
        &self,
        _at: OffsetDateTime,
        _at_most: u64,
    ) -> Result<Vec<ReadingCopyId>, CatalogError> {
        Ok(vec![])
    }
}

/// No reading copies' contents, as these cases are about the live work.
struct NoContents;

#[async_trait]
impl ReadingCopyContents for NoContents {
    async fn keep(
        &self,
        _transaction: &mut Transaction,
        _copy: &ReadingCopyId,
        _contents: &Contents,
    ) -> Result<(), CatalogError> {
        Ok(())
    }

    async fn contents_of(&self, _copy: &ReadingCopyId) -> Result<Option<Contents>, CatalogError> {
        Ok(None)
    }

    async fn copies_of(&self, _project: &ProjectLink) -> Result<Vec<ReadingCopyId>, CatalogError> {
        Ok(vec![])
    }

    async fn forget(
        &self,
        _transaction: &mut Transaction,
        _copy: &ReadingCopyId,
    ) -> Result<(), CatalogError> {
        Ok(())
    }
}

struct Outlines(HashMap<ProjectLink, WorkOutline>);

#[async_trait]
impl KnownWorks for Outlines {
    async fn keep_outline(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _sections: &[OutlinedSection],
        _version: u64,
    ) -> Result<bool, CatalogError> {
        Ok(false)
    }

    async fn keep_title(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _title: &str,
        _version: u64,
    ) -> Result<bool, CatalogError> {
        Ok(false)
    }

    async fn keep_language(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _language: Option<&str>,
        _version: u64,
    ) -> Result<bool, CatalogError> {
        Ok(false)
    }

    async fn forget_work(
        &self,
        _transaction: &mut Transaction,
        _project: &ProjectLink,
        _at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        Ok(())
    }

    async fn outline_of(&self, project: &ProjectLink) -> Result<Option<WorkOutline>, CatalogError> {
        Ok(self.0.get(project).cloned())
    }
}

struct Texts(HashMap<SceneLink, Vec<Block>>);

#[async_trait]
impl KnownSceneTexts for Texts {
    async fn keep(
        &self,
        _transaction: &mut Transaction,
        _scene: &SceneLink,
        _blocks: &[Block],
        _version: u64,
    ) -> Result<bool, CatalogError> {
        Ok(false)
    }

    async fn forget_scene(
        &self,
        _transaction: &mut Transaction,
        _scene: &SceneLink,
        _at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        Ok(())
    }

    async fn texts_of(
        &self,
        scenes: &[SceneLink],
    ) -> Result<HashMap<SceneLink, Vec<Block>>, CatalogError> {
        Ok(scenes
            .iter()
            .filter_map(|scene| self.0.get(scene).map(|text| (scene.clone(), text.clone())))
            .collect())
    }

    async fn note_trashing(
        &self,
        _transaction: &mut Transaction,
        _scene: &SceneLink,
        _in_the_trash: bool,
        _version: u64,
    ) -> Result<bool, CatalogError> {
        Ok(false)
    }

    async fn in_the_trash_among(
        &self,
        _scenes: &[SceneLink],
    ) -> Result<HashSet<SceneLink>, CatalogError> {
        Ok(HashSet::new())
    }
}

fn section(id: &str, depth: u8, scenes: &[&str]) -> OutlinedSection {
    OutlinedSection {
        section: SectionLink::from(id),
        depth,
        title: format!("Title of {id}"),
        scenes: scenes.iter().map(|scene| SceneLink::from(*scene)).collect(),
    }
}

fn text(words: &str) -> Vec<Block> {
    vec![Block::Paragraph(vec![Run::plain(words)])]
}

fn readings(sections: Vec<OutlinedSection>, texts: &[(&str, &str)]) -> ReadingsCore {
    let outline = WorkOutline {
        title: "The Loom".to_owned(),
        language: None,
        sections,
    };

    let tombstones = InMemoryTombstones::new();

    ReadingsCore::new(
        ReadingStores {
            events: Arc::new(InMemoryEventStore::new()),
            copies: Arc::new(NoCopies),
            reading_copy_contents: Arc::new(NoContents),
            followers: Arc::new(NobodyFollows),
            tombstones: Arc::new(tombstones.clone()),
            transactions: Arc::new(InMemoryTransactions::new()),
            throttles: Arc::new(InMemoryThrottles::default()),
        },
        Remembered {
            works: Arc::new(Outlines(HashMap::from([(
                ProjectLink::from("project_loom"),
                outline,
            )]))),
            scene_texts: Arc::new(Texts(
                texts
                    .iter()
                    .map(|(scene, words)| (SceneLink::from(*scene), text(words)))
                    .collect(),
            )),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            guest_access: Arc::new(InMemoryGuestAccess::new(tombstones)),
            access: AccessAuthorizer::new(Arc::new(InMemoryAccess::new())),
        },
        Arc::new(AllowingEverything),
        Arc::new(FixedClock::new(clock::at(1_700_000_000))),
    )
}

fn shape(parts: &[Part]) -> Vec<String> {
    parts
        .iter()
        .map(|part| match part {
            Part::Section { section, depth, .. } => {
                format!("{}{section}", "  ".repeat(*depth as usize))
            }
            Part::Scene { scene, .. } => format!("- {scene}"),
        })
        .collect()
}

#[tokio::test]
async fn the_work_lays_out_each_section_then_the_scenes_it_holds() {
    // given: a work of a part with two scenes and a nested chapter with one
    let readings = readings(
        vec![
            section("part_one", 0, &["scene_harbour", "scene_wall"]),
            section("chapter_market", 1, &["scene_stalls"]),
        ],
        &[
            ("scene_harbour", "The boats came in."),
            ("scene_wall", "Hedy counted them."),
            ("scene_stalls", "Fresh today."),
        ],
    );

    // when: the live work is asked for
    let work = readings
        .live_work("project_loom", &Agent::Local)
        .await
        .expect("the work should be put together");

    // then: it carries the outline's title
    assert_eq!(work.title, "The Loom");
    // and: each section comes before its scenes, at its depth, in reading order
    assert_eq!(
        shape(&work.parts),
        [
            "part_one",
            "- scene_harbour",
            "- scene_wall",
            "  chapter_market",
            "- scene_stalls",
        ]
    );
    // and: each scene holds its own text
    let Part::Scene { blocks, .. } = &work.parts[2] else {
        panic!("the third part is a scene");
    };
    assert_eq!(blocks, &text("Hedy counted them."));
}

#[tokio::test]
async fn a_section_that_holds_no_scene_is_its_heading_alone() {
    // given: a work whose first section holds nothing yet
    let readings = readings(
        vec![
            section("part_one", 0, &[]),
            section("part_two", 0, &["scene_harbour"]),
        ],
        &[("scene_harbour", "The boats came in.")],
    );

    // when: the live work is asked for
    let work = readings
        .live_work("project_loom", &Agent::Local)
        .await
        .expect("the work should be put together");

    // then: the empty section is a heading followed by the next
    assert_eq!(
        shape(&work.parts),
        ["part_one", "part_two", "- scene_harbour"]
    );
}

#[tokio::test]
async fn a_scene_whose_text_is_not_kept_yet_is_there_with_nothing_in_it() {
    // given: a work of two scenes, the text of one not kept yet
    let readings = readings(
        vec![section("part_one", 0, &["scene_harbour", "scene_new"])],
        &[("scene_harbour", "The boats came in.")],
    );

    // when: the live work is asked for
    let work = readings
        .live_work("project_loom", &Agent::Local)
        .await
        .expect("the work should be put together");

    // then: both scenes are in it, so a follower knows every scene the work holds
    assert_eq!(
        shape(&work.parts),
        ["part_one", "- scene_harbour", "- scene_new"]
    );
    // and: the one not kept yet has nothing in it
    assert!(matches!(
        &work.parts[2],
        Part::Scene { blocks, .. } if blocks.is_empty()
    ));
}

#[tokio::test]
async fn a_project_without_an_outline_is_not_there() {
    // given: the work of another project
    let readings = readings(vec![section("part_one", 0, &[])], &[]);

    // when: the live work of a project with no outline is asked for
    let refused = readings
        .live_work("project_unknown", &Agent::Local)
        .await
        .expect_err("a project without an outline has no work");

    // then: the project is not there
    assert!(matches!(refused, ReadingsError::ProjectNotThere));
}
