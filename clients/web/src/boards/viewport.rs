use crate::boards::model::{Size, Spot};

pub const NEARER: f64 = 1.1;
pub(super) const CLOSEST: f64 = 3.0;
pub(super) const FURTHEST: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Exact {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub(super) pan: Exact,
    pub zoom: f64,
}

impl Viewport {
    pub const RESTING: Self = Self {
        pan: Exact { x: 0.0, y: 0.0 },
        zoom: 1.0,
    };

    pub fn on_screen(&self, at: Spot) -> Spot {
        Spot {
            x: (at.x as f64 * self.zoom + self.pan.x).round() as i64,
            y: (at.y as f64 * self.zoom + self.pan.y).round() as i64,
        }
    }

    pub fn on_board(&self, at: Spot) -> Spot {
        let held = self.exactly(at);

        Spot {
            x: held.x.round() as i64,
            y: held.y.round() as i64,
        }
    }

    pub fn across(&self, by: Spot) -> Spot {
        Spot {
            x: (by.x as f64 / self.zoom).round() as i64,
            y: (by.y as f64 / self.zoom).round() as i64,
        }
    }

    pub fn tall(&self, size: Size) -> i64 {
        (size.height as f64 * self.zoom).round() as i64
    }

    pub fn panned(&self, by: Spot) -> Self {
        Self {
            pan: Exact {
                x: self.pan.x + by.x as f64,
                y: self.pan.y + by.y as f64,
            },
            zoom: self.zoom,
        }
    }

    pub fn zoomed(&self, towards: Spot, by: f64) -> Self {
        let zoom = (self.zoom * by).clamp(FURTHEST, CLOSEST);
        let held = self.exactly(towards);

        Self {
            pan: Exact {
                x: towards.x as f64 - held.x * zoom,
                y: towards.y as f64 - held.y * zoom,
            },
            zoom,
        }
    }

    pub fn pinched(&self, from: (Spot, Spot), to: (Spot, Spot)) -> Self {
        let (was, now) = (middle(from), middle(to));
        let moved = self.panned(Spot {
            x: now.x - was.x,
            y: now.y - was.y,
        });
        let (apart, apart_now) = (gap(from), gap(to));

        if apart < 1.0 || apart_now < 1.0 {
            return moved;
        }

        moved.zoomed(now, apart_now / apart)
    }

    fn exactly(&self, at: Spot) -> Exact {
        Exact {
            x: (at.x as f64 - self.pan.x) / self.zoom,
            y: (at.y as f64 - self.pan.y) / self.zoom,
        }
    }

    pub fn unzoomed(&self, around: Spot) -> Self {
        self.zoomed(around, 1.0 / self.zoom)
    }

    pub fn surface(&self) -> String {
        format!(
            "transform: translate({}px, {}px) scale({});",
            self.pan.x, self.pan.y, self.zoom
        )
    }

    pub fn grid(&self, apart: i64) -> String {
        format!(
            "background-position: {}px {}px; background-size: {}px {}px;",
            self.pan.x,
            self.pan.y,
            apart as f64 * self.zoom,
            apart as f64 * self.zoom
        )
    }

    pub fn as_percent(&self) -> String {
        format!("{}%", (self.zoom * 100.0).round())
    }
}

fn middle((one, other): (Spot, Spot)) -> Spot {
    Spot {
        x: (one.x + other.x) / 2,
        y: (one.y + other.y) / 2,
    }
}

fn gap((one, other): (Spot, Spot)) -> f64 {
    ((one.x - other.x) as f64).hypot((one.y - other.y) as f64)
}
