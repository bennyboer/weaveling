use std::fmt::{self, Display, Formatter};

use boards_contract::{BoardEventDTO, SizeDTO, SpotDTO};

use crate::ideas::model::IdeaId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoardId(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub x: i64,
    pub y: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub spot: Spot,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionedIdea {
    pub idea: IdeaId,
    pub spot: Spot,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub id: BoardId,
    pub version: u64,
    pub ideas: Vec<PositionedIdea>,
}

impl From<String> for BoardId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl Display for BoardId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Board {
    pub fn holds(&self, idea: &IdeaId) -> bool {
        self.ideas.iter().any(|held| &held.idea == idea)
    }

    pub fn taken_in(mut self, event: BoardEventDTO) -> Option<Self> {
        match event {
            BoardEventDTO::IdeaPinned { idea, at, size } => {
                let idea = IdeaId::from(idea);
                if self.holds(&idea) {
                    return None;
                }
                self.ideas.push(PositionedIdea {
                    idea,
                    spot: spot_of(at),
                    size: size_of(size),
                });
            }
            BoardEventDTO::IdeaMoved { idea, to } => self.held_mut(idea)?.spot = spot_of(to),
            BoardEventDTO::IdeaResized { idea, to } => self.held_mut(idea)?.size = size_of(to),
            BoardEventDTO::IdeaRaised { idea } => {
                let at = self.place_of(idea)?;
                let raised = self.ideas.remove(at);
                self.ideas.push(raised);
            }
            BoardEventDTO::IdeaUnpinned { idea } => {
                let at = self.place_of(idea)?;
                self.ideas.remove(at);
            }
            BoardEventDTO::Started { .. } | BoardEventDTO::Discarded => return None,
        }
        self.version += 1;

        Some(self)
    }

    fn place_of(&self, idea: String) -> Option<usize> {
        let idea = IdeaId::from(idea);

        self.ideas.iter().position(|held| held.idea == idea)
    }

    fn held_mut(&mut self, idea: String) -> Option<&mut PositionedIdea> {
        let at = self.place_of(idea)?;

        self.ideas.get_mut(at)
    }
}

fn spot_of(dto: SpotDTO) -> Spot {
    Spot { x: dto.x, y: dto.y }
}

fn size_of(dto: SizeDTO) -> Size {
    Size {
        width: dto.width,
        height: dto.height,
    }
}
