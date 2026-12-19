pub mod text;

use std::sync::Mutex;

use time::{Duration, OffsetDateTime};

pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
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
