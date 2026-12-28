use thiserror::Error;

/// How many of one thing may be kept in one place, such as the scenes of a project.
/// Each feature holds its own limits, next to where it checks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    what: &'static str,
    most: usize,
}

impl Limit {
    pub const fn of(what: &'static str, most: usize) -> Self {
        Self { what, most }
    }

    pub const fn most(&self) -> usize {
        self.most
    }

    /// The same limit, allowing so many instead, as the instance was told.
    pub const fn at_most(self, most: usize) -> Self {
        Self { most, ..self }
    }

    /// Refuses adding so many more where so many are held already, if that would pass the limit.
    pub fn assert_room_for(&self, adding: usize, held: usize) -> Result<(), LimitReached> {
        if held.saturating_add(adding) > self.most {
            return Err(LimitReached {
                what: self.what,
                most: self.most,
            });
        }

        Ok(())
    }
}

/// A refusal because a limit would be passed. It names what is limited and how many may be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("at most {most} {what} may be kept here")]
pub struct LimitReached {
    pub what: &'static str,
    pub most: usize,
}

/// The kind every feature refuses a limit reached as.
pub const LIMIT_REACHED: &str = "limit-reached";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_as_the_limit_fit_and_one_more_does_not() {
        // given: a limit of three
        let limit = Limit::of("things", 3);

        // expect: adding up to three fits
        assert_eq!(limit.assert_room_for(1, 2), Ok(()));
        assert_eq!(limit.assert_room_for(3, 0), Ok(()));
        // and: one more is refused, naming the limit
        assert_eq!(
            limit.assert_room_for(1, 3),
            Err(LimitReached {
                what: "things",
                most: 3
            })
        );
        assert_eq!(limit.assert_room_for(2, 2).map_err(|it| it.most), Err(3));
    }

    #[test]
    fn so_many_held_that_adding_overflows_is_refused() {
        // given: a limit of three
        let limit = Limit::of("things", 3);

        // expect: adding to a count beyond counting is refused
        assert!(limit.assert_room_for(1, usize::MAX).is_err());
    }
}
