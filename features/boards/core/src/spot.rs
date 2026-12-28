use std::fmt::{self, Display, Formatter};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spot {
    pub x: i64,
    pub y: i64,
}

impl Spot {
    pub const ORIGIN: Self = Self::at(0, 0);
    pub const FARTHEST: i64 = 1_000_000;

    pub const fn at(x: i64, y: i64) -> Self {
        Self { x, y }
    }

    /// Whether it lies at most so far from the origin, either way.
    pub fn is_within_reach(&self) -> bool {
        self.x.unsigned_abs() <= Self::FARTHEST.unsigned_abs()
            && self.y.unsigned_abs() <= Self::FARTHEST.unsigned_abs()
    }
}

impl Display for Spot {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_may_sit_anywhere_including_behind_the_origin() {
        // when: a spot is made behind the origin
        let behind = Spot::at(-4_000, -12);

        // then: it keeps where it was put
        assert_eq!(behind.x, -4_000);
        assert_eq!(behind.y, -12);
    }

    #[test]
    fn a_spot_lies_at_most_a_million_from_the_origin_either_way() {
        // expect: the farthest spots are within reach
        assert!(Spot::at(1_000_000, -1_000_000).is_within_reach());
        // and: one step farther is not, nor the very ends of the line
        assert!(!Spot::at(1_000_001, 0).is_within_reach());
        assert!(!Spot::at(0, -1_000_001).is_within_reach());
        assert!(!Spot::at(i64::MIN, 0).is_within_reach());
    }

    #[test]
    fn two_spots_at_the_same_place_are_the_same_spot() {
        // expect: spots are the same exactly when their places are
        assert_eq!(Spot::at(3, 4), Spot::at(3, 4));
        assert_ne!(Spot::at(3, 4), Spot::at(4, 3));
    }

    #[test]
    fn a_spot_reads_as_a_coordinate() {
        // expect: a spot reads as a coordinate
        assert_eq!(Spot::at(3, -4).to_string(), "(3, -4)");
    }
}
