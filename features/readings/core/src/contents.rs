use std::collections::BTreeSet;

use crate::link::{AssetLink, ProjectLink, SceneLink, SectionLink};

/// The text of a book as a reader sees it, in reading order.
/// Sections and scenes follow each other flat; a section's depth says how far it is nested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    pub project: ProjectLink,
    pub title: String,
    /// The language the work is written in, as a language tag, where the project's details name one.
    pub language: Option<String>,
    pub parts: Vec<Part>,
}

impl Contents {
    /// The assets its scenes show in figures, those in quotes and lists too.
    pub fn assets(&self) -> BTreeSet<AssetLink> {
        let mut shown = BTreeSet::new();
        for part in &self.parts {
            if let Part::Scene { blocks, .. } = part {
                figures_in(blocks, &mut shown);
            }
        }

        shown
    }
}

fn figures_in(blocks: &[Block], shown: &mut BTreeSet<AssetLink>) {
    for block in blocks {
        match block {
            Block::Figure { asset, .. } => {
                shown.insert(asset.clone());
            }
            Block::Quote(inside) => figures_in(inside, shown),
            Block::List { items, .. } => {
                for item in items {
                    figures_in(item, shown);
                }
            }
            Block::Paragraph(_) | Block::Heading { .. } | Block::Code(_) | Block::Rule => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Section {
        section: SectionLink,
        depth: u8,
        title: String,
    },
    Scene {
        scene: SceneLink,
        blocks: Vec<Block>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Run>),
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    Quote(Vec<Block>),
    List {
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
    Code(String),
    Rule,
    Figure {
        asset: AssetLink,
        size: FigureSize,
        caption: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigureSize {
    Small,
    Medium,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Text { text: String, marks: Marks },
    Break,
}

impl Run {
    pub fn plain(text: &str) -> Self {
        Self::Text {
            text: text.to_owned(),
            marks: Marks::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub emphasis: bool,
    pub strong: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_figure(asset: &str) -> Block {
        Block::Figure {
            asset: AssetLink::from(asset),
            size: FigureSize::Medium,
            caption: String::new(),
        }
    }

    #[test]
    fn the_assets_of_a_book_are_those_its_figures_show_nested_ones_too_each_once() {
        // given: two scenes showing assets, one in a quote and one in a list, and one shown twice
        let contents = Contents {
            project: ProjectLink::from("project_loom"),
            title: "The Loom".to_owned(),
            language: None,
            parts: vec![
                Part::Scene {
                    scene: SceneLink::from("scene_harbour"),
                    blocks: vec![
                        a_figure("asset_map"),
                        Block::Quote(vec![a_figure("asset_letter")]),
                    ],
                },
                Part::Scene {
                    scene: SceneLink::from("scene_market"),
                    blocks: vec![
                        Block::List {
                            ordered: false,
                            items: vec![vec![a_figure("asset_stall")]],
                        },
                        a_figure("asset_map"),
                    ],
                },
            ],
        };

        // expect: each figure once
        assert_eq!(
            contents.assets(),
            BTreeSet::from(["asset_letter", "asset_map", "asset_stall"].map(AssetLink::from))
        );
    }
}
