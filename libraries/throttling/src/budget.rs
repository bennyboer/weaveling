use thiserror::Error;
use time::Duration;

use crate::Tries;

/// A number of tries in each stretch of time, shared out between named shares.
/// Each share gets a part of it, given in percent and rounded down.
/// What no share gets is left to everything else, named by no share.
/// The shares are counted apart, so one used up holds back no other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    tries: u32,
    per: Duration,
    shares: Vec<Share>,
}

/// A part of a budget, given in percent of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub percent: u8,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Unshareable {
    #[error("the shares come to {given}%, more than the whole budget")]
    MoreThanTheWhole { given: u32 },
    #[error("the share '{name}' is named twice")]
    NamedTwice { name: String },
    #[error("a budget is counted afresh after a day at most, as tries are forgotten then")]
    LongerThanADay,
    #[error("a budget is counted over a second at least")]
    ShorterThanASecond,
}

impl Budget {
    /// A budget of so many tries in each stretch of time, counted afresh with each new one.
    /// A stretch is a second at least and a day at most, as counts of tries are forgotten after a day.
    pub fn new(tries: u32, per: Duration, shares: Vec<Share>) -> Result<Self, Unshareable> {
        if per > Tries::FORGOTTEN_AFTER {
            return Err(Unshareable::LongerThanADay);
        }
        if per < Duration::SECOND {
            return Err(Unshareable::ShorterThanASecond);
        }
        let given: u32 = shares.iter().map(|share| u32::from(share.percent)).sum();
        if given > 100 {
            return Err(Unshareable::MoreThanTheWhole { given });
        }
        for (at, share) in shares.iter().enumerate() {
            if shares[..at]
                .iter()
                .any(|earlier| earlier.name == share.name)
            {
                return Err(Unshareable::NamedTwice {
                    name: share.name.clone(),
                });
            }
        }

        Ok(Self { tries, per, shares })
    }

    pub fn tries(&self) -> u32 {
        self.tries
    }

    pub fn per(&self) -> Duration {
        self.per
    }

    pub fn shares(&self) -> &[Share] {
        &self.shares
    }

    /// How many tries in each stretch the share of that name gets,
    /// or, for a name no share has, what is left to everything else.
    pub fn tries_of(&self, name: &str) -> u32 {
        match self.shares.iter().find(|share| share.name == name) {
            Some(share) => self.part(share.percent),
            None => self.left_to_the_rest(),
        }
    }

    /// How many tries in each stretch are left to everything named by no share.
    pub fn left_to_the_rest(&self) -> u32 {
        let shared: u32 = self
            .shares
            .iter()
            .map(|share| self.part(share.percent))
            .sum();

        self.tries - shared
    }

    fn part(&self, percent: u8) -> u32 {
        let part = u64::from(self.tries) * u64::from(percent) / 100;

        u32::try_from(part).expect("a part of the budget is never more than the budget")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(name: &str, percent: u8) -> Share {
        Share {
            name: name.to_owned(),
            percent,
        }
    }

    #[test]
    fn each_share_gets_its_part_rounded_down_and_the_rest_gets_what_is_left() {
        // given: a budget of 105 each hour, shared out 30, 30 and 30 percent
        let budget = Budget::new(
            105,
            Duration::hours(1),
            vec![share("codes", 30), share("notices", 30), share("links", 30)],
        )
        .expect("ninety percent fits");

        // when: each share is asked for, and one named by no share
        let parts = [
            budget.tries_of("codes"),
            budget.tries_of("notices"),
            budget.tries_of("links"),
            budget.tries_of("anything else"),
        ];

        // then: each share gets 31, and the rest gets the 12 left over
        assert_eq!(parts, [31, 31, 31, 12]);
        assert_eq!(budget.left_to_the_rest(), 12);
    }

    #[test]
    fn a_budget_with_no_shares_leaves_it_all_to_the_rest() {
        // given: a budget of 50 each hour with no shares
        let budget = Budget::new(50, Duration::hours(1), Vec::new()).expect("no shares fit");

        // when: a name is asked for
        let part = budget.tries_of("codes");

        // then: it gets the whole budget
        assert_eq!(part, 50);
    }

    #[test]
    fn shares_of_more_than_the_whole_are_refused() {
        // given: shares of 60 and 41 percent
        let shares = vec![share("codes", 60), share("notices", 41)];

        // when: a budget is made of them
        let refused = Budget::new(100, Duration::hours(1), shares);

        // then: it is refused, telling how much was given
        assert_eq!(refused, Err(Unshareable::MoreThanTheWhole { given: 101 }));
    }

    #[test]
    fn a_share_named_twice_is_refused() {
        // given: two shares of the same name
        let shares = vec![share("codes", 10), share("codes", 20)];

        // when: a budget is made of them
        let refused = Budget::new(100, Duration::hours(1), shares);

        // then: it is refused, naming the share
        assert_eq!(
            refused,
            Err(Unshareable::NamedTwice {
                name: "codes".to_owned()
            })
        );
    }

    #[test]
    fn a_budget_counted_over_more_than_a_day_is_refused() {
        // given: a budget counted over two days
        let per = Duration::days(2);

        // when: it is made
        let refused = Budget::new(100, per, Vec::new());

        // then: it is refused, as tries are forgotten after a day
        assert_eq!(refused, Err(Unshareable::LongerThanADay));
    }

    #[test]
    fn a_budget_counted_over_less_than_a_second_is_refused() {
        // expect: a budget counted over no time, or less than none, is refused
        for per in [Duration::ZERO, Duration::seconds(-5)] {
            assert_eq!(
                Budget::new(100, per, Vec::new()),
                Err(Unshareable::ShorterThanASecond)
            );
        }
    }

    #[test]
    fn the_whole_budget_may_be_shared_out() {
        // given: shares of 50 and 50 percent
        let budget = Budget::new(
            10,
            Duration::hours(1),
            vec![share("codes", 50), share("notices", 50)],
        )
        .expect("the whole fits");

        // when: the rest is asked for
        let rest = budget.left_to_the_rest();

        // then: nothing is left to it
        assert_eq!(rest, 0);
    }
}
