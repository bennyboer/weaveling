use fluent_bundle::FluentArgs;
use time::{OffsetDateTime, UtcOffset};

use crate::speech;

/// Now, as the browser's clock tells it.
pub fn now() -> OffsetDateTime {
    let millis = js_sys::Date::now() as i64;

    OffsetDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

pub fn human_time(moment: OffsetDateTime) -> String {
    let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);

    told(moment.to_offset(here))
}

/// The day a moment falls on, in the reader's local time zone.
pub fn human_day(moment: OffsetDateTime) -> String {
    let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let moment = moment.to_offset(here);
    let mut args = FluentArgs::new();
    args.set("day", moment.day());
    args.set("month", u8::from(moment.month()));
    args.set("year", moment.year().to_string());

    speech::say_with_args("day", &args)
}

/// How long ago a moment was, for something noted lately: just now, minutes or hours ago,
/// and from a day on, the day it fell on.
pub fn how_long_ago(moment: OffsetDateTime) -> String {
    let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);

    crate::moment::ago(moment.to_offset(here), crate::moment::now())
}

fn ago(moment: OffsetDateTime, now: OffsetDateTime) -> String {
    let gone = now - moment;
    let mut args = FluentArgs::new();
    if gone.whole_minutes() < 1 {
        return speech::say("ago-just-now");
    }
    if gone.whole_hours() < 1 {
        args.set("minutes", gone.whole_minutes());
        return speech::say_with_args("ago-minutes", &args);
    }
    if gone.whole_days() < 1 {
        args.set("hours", gone.whole_hours());
        return speech::say_with_args("ago-hours", &args);
    }
    args.set("day", moment.day());
    args.set("month", u8::from(moment.month()));
    args.set("year", moment.year().to_string());

    speech::say_with_args("day", &args)
}

fn told(moment: OffsetDateTime) -> String {
    let mut args = FluentArgs::new();
    args.set("day", moment.day());
    args.set("month", u8::from(moment.month()));
    args.set("year", moment.year().to_string());
    args.set("hour", format!("{:02}", moment.hour()));
    args.set("minute", format!("{:02}", moment.minute()));

    speech::say_with_args("moment", &args)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_moment_is_told_by_its_day_month_year_and_time() {
        // expect: the day, the month by name, the year and the time to the minute
        assert_eq!(told(datetime!(2026-10-10 09:01 UTC)), "10 Oct 2026, 09:01");
    }

    #[test]
    fn a_moment_lately_is_told_by_how_long_ago_it_was() {
        // given: now
        let now = datetime!(2026-12-16 22:30 UTC);

        // expect: just now within a minute, then minutes, then hours
        assert_eq!(ago(datetime!(2026-12-16 22:29:30 UTC), now), "just now");
        assert_eq!(ago(datetime!(2026-12-16 22:28 UTC), now), "2 min ago");
        assert_eq!(ago(datetime!(2026-12-16 20:00 UTC), now), "2 h ago");
    }

    #[test]
    fn a_moment_a_day_or_more_ago_is_told_by_its_day() {
        // expect: the day it fell on, without the time
        assert_eq!(
            ago(
                datetime!(2026-12-15 22:30 UTC),
                datetime!(2026-12-16 22:30 UTC)
            ),
            "15 Dec 2026"
        );
    }

    #[test]
    fn the_first_and_last_months_are_named_and_the_day_is_not_padded() {
        // expect: january and december named, a single digit day unpadded
        assert_eq!(told(datetime!(2026-01-05 23:59 UTC)), "5 Jan 2026, 23:59");
        assert_eq!(told(datetime!(2026-12-31 00:00 UTC)), "31 Dec 2026, 00:00");
    }
}
