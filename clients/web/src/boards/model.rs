use boards_contract::{BoardEventDTO, SizeDTO, SpotDTO};

use crate::ideas::model::IdeaId;

crate::shared::ids::id! {
    /// Names a board of ideas.
    BoardId
}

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
                    spot: crate::boards::model::to_spot(at),
                    size: crate::boards::model::to_size(size),
                });
            }
            BoardEventDTO::IdeaMoved { idea, to } => {
                self.held_mut(idea)?.spot = crate::boards::model::to_spot(to)
            }
            BoardEventDTO::IdeaResized { idea, to } => {
                self.held_mut(idea)?.size = crate::boards::model::to_size(to)
            }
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

pub fn to_spot(dto: SpotDTO) -> Spot {
    Spot { x: dto.x, y: dto.y }
}

pub fn to_size(dto: SizeDTO) -> Size {
    Size {
        width: dto.width,
        height: dto.height,
    }
}
