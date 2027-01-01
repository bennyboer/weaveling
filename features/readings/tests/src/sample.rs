use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use readings_core::{
    Block, CatalogError, KnownSceneTexts, KnownWorks, Marks, OutlinedSection, ProjectLink, Run,
    SceneLink, SectionLink, WorkOutline,
};
use time::OffsetDateTime;
use transactions::Transaction;

/// The same small work for every project, for cases about something other than how the work is kept.
/// It keeps nothing it is told.
pub struct SampleWork;

#[async_trait]
impl KnownWorks for SampleWork {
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

    async fn outline_of(
        &self,
        _project: &ProjectLink,
    ) -> Result<Option<WorkOutline>, CatalogError> {
        Ok(Some(WorkOutline {
            title: "The Loom".to_owned(),
            language: None,
            sections: vec![
                OutlinedSection {
                    section: SectionLink::from("section_morning"),
                    depth: 0,
                    title: "Morning".to_owned(),
                    scenes: vec![
                        SceneLink::from("scene_harbour"),
                        SceneLink::from("scene_wall"),
                    ],
                },
                OutlinedSection {
                    section: SectionLink::from("section_market"),
                    depth: 1,
                    title: "The market".to_owned(),
                    scenes: vec![SceneLink::from("scene_stalls")],
                },
            ],
        }))
    }
}

#[async_trait]
impl KnownSceneTexts for SampleWork {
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
            .filter_map(|scene| text_of(scene.as_str()).map(|text| (scene.clone(), text)))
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

fn text_of(scene: &str) -> Option<Vec<Block>> {
    match scene {
        "scene_harbour" => Some(vec![
            Block::Paragraph(vec![
                Run::plain("The boats came in before the light did, "),
                Run::Text {
                    text: "one by one".to_owned(),
                    marks: Marks {
                        emphasis: true,
                        ..Marks::default()
                    },
                },
                Run::plain(", their lamps swinging."),
            ]),
            Block::Paragraph(vec![Run::plain(
                "Hedy counted them from the wall and lost count twice.",
            )]),
        ]),
        "scene_wall" => Some(vec![Block::Paragraph(vec![Run::plain(
            "By the time the last lamp was in, she had stopped pretending she was counting at all.",
        )])]),
        "scene_stalls" => Some(vec![
            Block::Quote(vec![Block::Paragraph(vec![Run::plain(
                "Fresh today, fresh tomorrow.",
            )])]),
            Block::Rule,
            Block::Paragraph(vec![
                Run::plain("Nobody believed the sign."),
                Run::Break,
                Run::Text {
                    text: "Everybody bought the fish.".to_owned(),
                    marks: Marks {
                        strong: true,
                        ..Marks::default()
                    },
                },
            ]),
        ]),
        _ => None,
    }
}
