use time::{Duration, OffsetDateTime};

/// How close to its end a thing in the trash is told as soon gone, rather than by its date.
const SOON: Duration = Duration::days(3);

/// What kind of thing lies in a project's trash, which decides which feature restores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrashedKind {
    Scene,
    #[expect(dead_code, reason = "made once T4 deletes ideas")]
    Idea,
}

impl TrashedKind {
    pub fn message(self) -> &'static str {
        match self {
            Self::Scene => "trashed-kind-scene",
            Self::Idea => "trashed-kind-idea",
        }
    }
}

/// A scene or an idea in a project's trash: what it was called, who deleted it,
/// and until when it can be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trashed {
    pub kind: TrashedKind,
    pub id: String,
    pub title: String,
    pub deleted_by: String,
    pub until: OffsetDateTime,
}

/// In how many days a thing in the trash is gone for good, counting a day begun as a whole one,
/// once that is soon; until then nothing, as its date tells it well enough.
pub fn days_left(until: OffsetDateTime, now: OffsetDateTime) -> Option<i64> {
    let left = until - now;
    if left > SOON {
        return None;
    }
    let whole = left.whole_days();

    Some(
        if left > Duration::days(whole) {
            whole + 1
        } else {
            whole
        }
        .max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_long_from_its_end_is_told_by_its_date() {
        // given: now
        let now = OffsetDateTime::UNIX_EPOCH;

        // expect: nothing told of days while more than three are left
        assert_eq!(days_left(now + Duration::days(29), now), None);
        assert_eq!(days_left(now + Duration::hours(73), now), None);
    }

    #[test]
    fn a_thing_near_its_end_is_told_in_days_a_day_begun_counting_whole() {
        // given: now
        let now = OffsetDateTime::UNIX_EPOCH;

        // expect: three days left exactly
        assert_eq!(days_left(now + Duration::days(3), now), Some(3));
        // and: a day and a little more as two
        assert_eq!(days_left(now + Duration::hours(25), now), Some(2));
        // and: a few hours, or a moment already past, as one
        assert_eq!(days_left(now + Duration::hours(5), now), Some(1));
        assert_eq!(days_left(now - Duration::hours(1), now), Some(1));
    }
}
