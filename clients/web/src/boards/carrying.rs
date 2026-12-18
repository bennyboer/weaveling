use crate::boards::model::{Placement, Size, Spot};
use crate::ideas::model::IdeaId;

pub const GRID: i64 = 5;
const LEAP: i64 = 40;
const DRAG_BEGINS: i64 = 4;
pub const CARD: Size = Size {
    width: 168,
    height: 84,
};
pub(super) const SMALLEST: Size = Size {
    width: 80,
    height: 40,
};

pub const EVERY_HANDLE: [Held; 8] = [
    Held::Top,
    Held::Bottom,
    Held::Left,
    Held::Right,
    Held::TopLeft,
    Held::TopRight,
    Held::BottomLeft,
    Held::BottomRight,
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Whole,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Carrying {
    pub idea: IdeaId,
    pub held: Held,
    pub from: Placement,
    pub grabbed_at: Spot,
    pub by: Spot,
}

impl Held {
    pub fn side(&self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    fn pulls_left(&self) -> bool {
        matches!(self, Self::Left | Self::TopLeft | Self::BottomLeft)
    }

    fn pulls_right(&self) -> bool {
        matches!(self, Self::Right | Self::TopRight | Self::BottomRight)
    }

    fn pulls_top(&self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }

    fn pulls_bottom(&self) -> bool {
        matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight)
    }
}

impl Carrying {
    pub fn dragging(&self) -> bool {
        self.by.x.abs().max(self.by.y.abs()) >= DRAG_BEGINS
    }

    pub fn landing(&self) -> Placement {
        if !self.dragging() {
            return self.from;
        }

        if self.held == Held::Whole {
            return Placement {
                spot: snapped(Spot {
                    x: self.from.spot.x + self.by.x,
                    y: self.from.spot.y + self.by.y,
                }),
                size: self.from.size,
            };
        }

        let far = Spot {
            x: self.from.spot.x + self.from.size.width,
            y: self.from.spot.y + self.from.size.height,
        };
        let left = match self.held.pulls_left() {
            true => onto_grid(self.from.spot.x + self.by.x).min(far.x - SMALLEST.width),
            false => self.from.spot.x,
        };
        let top = match self.held.pulls_top() {
            true => onto_grid(self.from.spot.y + self.by.y).min(far.y - SMALLEST.height),
            false => self.from.spot.y,
        };
        let right = match self.held.pulls_right() {
            true => onto_grid(far.x + self.by.x).max(left + SMALLEST.width),
            false => far.x,
        };
        let bottom = match self.held.pulls_bottom() {
            true => onto_grid(far.y + self.by.y).max(top + SMALLEST.height),
            false => far.y,
        };

        Placement {
            spot: Spot { x: left, y: top },
            size: Size {
                width: right - left,
                height: bottom - top,
            },
        }
    }
}

pub fn nudge(key: &str, leaping: bool, from: Spot) -> Option<Spot> {
    let by = if leaping { LEAP } else { GRID };
    let (x, y) = match key {
        "ArrowLeft" => (-by, 0),
        "ArrowRight" => (by, 0),
        "ArrowUp" => (0, -by),
        "ArrowDown" => (0, by),
        _ => return None,
    };

    Some(snapped(Spot {
        x: from.x + x,
        y: from.y + y,
    }))
}

pub fn snapped(loose: Spot) -> Spot {
    Spot {
        x: onto_grid(loose.x),
        y: onto_grid(loose.y),
    }
}

fn onto_grid(loose: i64) -> i64 {
    (loose + GRID / 2).div_euclid(GRID) * GRID
}
