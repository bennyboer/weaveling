pub mod text;

use std::sync::Mutex;

use time::{Duration, OffsetDateTime};

pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    /// The present, to the microsecond, as every database keeps it.
    fn now(&self) -> OffsetDateTime {
        crate::to_the_microsecond(OffsetDateTime::now_utc())
    }
}

/// A moment without what lies below a microsecond.
pub fn to_the_microsecond(at: OffsetDateTime) -> OffsetDateTime {
    at.replace_nanosecond(at.nanosecond() / 1_000 * 1_000)
        .expect("a nanosecond rounded down is still a nanosecond")
}

/// A moment as it is stored: the microseconds since the Unix epoch.
/// What lies below a microsecond is dropped.
pub fn in_microseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos().div_euclid(1_000))
        .expect("a moment fits a signed 64-bit column")
}

/// The moment stored as microseconds since the Unix epoch, or none if no moment is that far away.
pub fn from_microseconds(microseconds: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(microseconds) * 1_000).ok()
}

#[derive(Debug)]
pub struct FixedClock {
    now: Mutex<OffsetDateTime>,
}

impl FixedClock {
    pub fn new(now: OffsetDateTime) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    pub fn set(&self, now: OffsetDateTime) {
        *self.now.lock().expect("clock lock poisoned") = now;
    }
}

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        *self.now.lock().expect("clock lock poisoned")
    }
}

/// The moment `seconds` after the Unix epoch.
/// Tests and their suites use it to write an instant.
/// A clock that moves on a millisecond each time it is read, so what happens one after another
/// happens at times one after another, as on a real clock. A test may set it to a time of its own.
#[derive(Debug)]
pub struct TickingClock {
    now: Mutex<OffsetDateTime>,
}

impl TickingClock {
    pub fn at(now: OffsetDateTime) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    pub fn set(&self, now: OffsetDateTime) {
        *self.now.lock().expect("clock lock poisoned") = now;
    }
}

impl Clock for TickingClock {
    fn now(&self) -> OffsetDateTime {
        let mut now = self.now.lock().expect("clock lock poisoned");
        let read = *now;
        *now += Duration::milliseconds(1);

        read
    }
}

pub fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::seconds(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_clock_reports_a_plausible_present() {
        // expect: the system clock reports a moment after its writing
        assert!(SystemClock.now().unix_timestamp() > 1_700_000_000);
    }

    #[test]
    fn the_system_clock_reports_whole_microseconds() {
        // expect: nothing below a microsecond
        assert_eq!(SystemClock.now().nanosecond() % 1_000, 0);
    }

    #[test]
    fn a_moment_is_stored_as_microseconds_and_read_back() {
        // given: a moment with a part below a microsecond, before and after the epoch
        let after = at(1_000) + Duration::nanoseconds(1_234_567);
        let before = at(-1_000) + Duration::nanoseconds(1_234_567);

        // when: they are stored
        let stored = (in_microseconds(after), in_microseconds(before));

        // then: they are kept to the microsecond, rounded down
        assert_eq!(stored, (1_000_001_234, -999_998_766));
        // and: read back as that microsecond
        assert_eq!(from_microseconds(stored.0), Some(to_the_microsecond(after)));
        assert_eq!(
            from_microseconds(stored.1),
            Some(to_the_microsecond(before))
        );
        assert_eq!(
            to_the_microsecond(after),
            at(1_000) + Duration::nanoseconds(1_234_000)
        );
    }

    #[test]
    fn microseconds_past_any_moment_are_read_as_none() {
        // expect: a value past any moment is none
        assert_eq!(from_microseconds(i64::MAX), None);
    }

    #[test]
    fn a_fixed_clock_reports_the_moment_it_was_given() {
        // given: a fixed clock
        let clock = FixedClock::new(at(1_000));

        // then: it reports the moment it was given
        assert_eq!(clock.now(), at(1_000));
    }

    #[test]
    fn a_fixed_clock_can_be_moved_forward() {
        // given: a fixed clock
        let clock = FixedClock::new(at(1_000));

        // when: it is moved forward
        clock.set(at(2_000));

        // then: it reports the new moment
        assert_eq!(clock.now(), at(2_000));
    }

    #[test]
    fn a_ticking_clock_moves_on_a_millisecond_each_time_it_is_read() {
        // given: a ticking clock at a time
        let clock = TickingClock::at(crate::at(1_000));

        // when: it is read twice
        let first = clock.now();
        let second = clock.now();

        // then: the second reading is a millisecond after the first
        assert_eq!(first, crate::at(1_000));
        assert_eq!(second - first, Duration::milliseconds(1));

        // when: it is set to another time
        clock.set(crate::at(5_000));

        // then: it reads that time next
        assert_eq!(clock.now(), crate::at(5_000));
    }
}
