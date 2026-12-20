use time::{Date, Duration, OffsetDateTime, Time, UtcOffset};

use crate::outline::model::SectionId;
use crate::readings::model::OutlinedSection;
use crate::scenes::model::SceneId;

/// What of the work the dialog for a reading copy starts with chosen: the whole work,
/// or, as the writing view asks from a section's or a scene's menu, that section or that scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChosenAtFirst {
    Work,
    Section(SectionId),
    Scene(SceneId),
}

/// How long a copy is open for reading and feedback, as chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenFor {
    Days(i64),
    NoEnd,
    Until(Date),
}

/// How long a copy is kept before it is deleted with its feedback, as chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptFor {
    Days(i64),
    Ever,
    Until(Date),
}

/// The moments a copy closes and is deleted, from what was chosen.
/// A copy cannot stay open beyond its deletion, so it closes when it is deleted if that comes first.
pub fn times(
    now: OffsetDateTime,
    here: UtcOffset,
    open: OpenFor,
    kept: KeptFor,
) -> (Option<OffsetDateTime>, Option<OffsetDateTime>) {
    let deleted_on = match kept {
        KeptFor::Days(days) => Some(now + Duration::days(days)),
        KeptFor::Ever => None,
        KeptFor::Until(day) => Some(end_of(day, here)),
    };
    let open_until = match open {
        OpenFor::Days(days) => Some(now + Duration::days(days)),
        OpenFor::NoEnd => None,
        OpenFor::Until(day) => Some(end_of(day, here)),
    };
    let open_until = match (open_until, deleted_on) {
        (Some(open), Some(deleted)) => Some(open.min(deleted)),
        (None, deleted) => deleted,
        (open, None) => open,
    };

    (open_until, deleted_on)
}

/// The last moment of a day where the reader is.
fn end_of(day: Date, here: UtcOffset) -> OffsetDateTime {
    day.with_time(Time::from_hms(23, 59, 59).expect("a time of day"))
        .assume_offset(here)
}

/// The run of sections chosen, as the first and last of their places in reading order, after one is ticked.
/// Ticking one outside the run reaches the run out to it, so the ones between are chosen too.
/// Ticking the run's first or last takes it out; ticking one inside ends the run there.
pub fn ticked(run: Option<(usize, usize)>, at: usize) -> Option<(usize, usize)> {
    let Some((first, last)) = run else {
        return Some((at, at));
    };

    if at < first {
        Some((at, last))
    } else if at > last {
        Some((first, at))
    } else if first == last {
        None
    } else if at == first {
        Some((first + 1, last))
    } else if at == last {
        Some((first, last - 1))
    } else {
        Some((first, at))
    }
}

/// The run of sections a section stands for, as places in reading order:
/// from the section to the last of the sections under it, as a section holds those under it.
pub fn run_of_section(sections: &[OutlinedSection], section: &SectionId) -> Option<(usize, usize)> {
    let first = sections
        .iter()
        .position(|outlined| &outlined.section == section)?;
    let depth = sections[first].depth;
    let under = sections[first + 1..]
        .iter()
        .take_while(|outlined| outlined.depth > depth)
        .count();

    Some((first, first + under))
}

/// The run of one scene, as its place among all scenes in reading order.
pub fn run_of_scene(sections: &[OutlinedSection], scene: &SceneId) -> Option<(usize, usize)> {
    let at = sections
        .iter()
        .flat_map(|outlined| &outlined.scenes)
        .position(|each| each == scene)?;

    Some((at, at))
}

/// How a copy's time is moved later: left as it is, by so many days, to no end, or until a later day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extending {
    AsItIs,
    Days(i64),
    NoEnd,
    Until(Date),
}

/// A copy's times as they stand, and how each is to be moved later: until when it is open, and when it is deleted.
/// The days are counted from now, where the reader is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimesToExtend {
    pub now: OffsetDateTime,
    pub here: UtcOffset,
    /// Until when the copy is open and when it is deleted, as they stand.
    pub stands: (Option<OffsetDateTime>, Option<OffsetDateTime>),
    pub open: Extending,
    pub kept: Extending,
}

/// A copy's times once extended, which only ever move later.
/// Days are counted from where a time stands now, or from now if it has passed; a day earlier than where it stands is not taken.
/// A time with no end stays so, and the copy still never stays open beyond its deletion.
pub fn extended(times: TimesToExtend) -> (Option<OffsetDateTime>, Option<OffsetDateTime>) {
    let TimesToExtend {
        now,
        here,
        stands: (open_until, deleted_on),
        open,
        kept,
    } = times;
    let later = |stands: Option<OffsetDateTime>, moved: Extending| match (stands, moved) {
        (None, _) => None,
        (stands, Extending::AsItIs) => stands,
        (Some(stands), Extending::Days(days)) => Some(stands.max(now) + Duration::days(days)),
        (Some(_), Extending::NoEnd) => None,
        (Some(stands), Extending::Until(day)) => Some(end_of(day, here).max(stands)),
    };
    let deleted_on = later(deleted_on, kept);
    let open_until = match (later(open_until, open), deleted_on) {
        (Some(open), Some(deleted)) => Some(open.min(deleted)),
        (None, deleted) => deleted,
        (open, None) => open,
    };

    (open_until, deleted_on)
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-11-18 10:00 UTC);

    #[test]
    fn a_copy_closes_and_is_deleted_as_many_days_on_as_chosen() {
        // when: a copy is open for 30 days and kept for 90
        let (open_until, deleted_on) =
            times(NOW, UtcOffset::UTC, OpenFor::Days(30), KeptFor::Days(90));

        // then: it closes and is deleted that many days from now
        assert_eq!(open_until, Some(NOW + Duration::days(30)));
        assert_eq!(deleted_on, Some(NOW + Duration::days(90)));
    }

    #[test]
    fn a_copy_never_stays_open_beyond_its_deletion() {
        // when: a copy is chosen open for 90 days, or with no end, but kept for 30
        let longer = times(NOW, UtcOffset::UTC, OpenFor::Days(90), KeptFor::Days(30));
        let endless = times(NOW, UtcOffset::UTC, OpenFor::NoEnd, KeptFor::Days(30));

        // then: it closes when it is deleted
        for (open_until, deleted_on) in [longer, endless] {
            assert_eq!(open_until, deleted_on);
            assert_eq!(deleted_on, Some(NOW + Duration::days(30)));
        }
    }

    #[test]
    fn a_copy_kept_for_good_may_stay_open_with_no_end() {
        // expect: open with no end and kept for good, it has neither moment
        assert_eq!(
            times(NOW, UtcOffset::UTC, OpenFor::NoEnd, KeptFor::Ever),
            (None, None)
        );
    }

    #[test]
    fn a_day_chosen_lasts_until_its_end_where_the_reader_is() {
        // when: a copy is open until a day, for a reader two hours east
        let here = UtcOffset::from_hms(2, 0, 0).expect("an offset");
        let (open_until, _) = times(
            NOW,
            here,
            OpenFor::Until(date!(2026 - 12 - 17)),
            KeptFor::Ever,
        );

        // then: it is open to the last moment of that day there
        assert_eq!(open_until, Some(datetime!(2026-12-17 23:59:59 +2)));
    }

    #[test]
    fn ticking_a_section_further_away_takes_in_the_ones_between() {
        // given: one section ticked
        let run = ticked(None, 3);
        assert_eq!(run, Some((3, 3)));

        // when: one further on, and then one before, are ticked
        let further = ticked(run, 6);
        let before = ticked(further, 1);

        // then: the run reaches out to each
        assert_eq!(further, Some((3, 6)));
        assert_eq!(before, Some((1, 6)));
    }

    #[test]
    fn ticking_the_end_of_the_run_takes_it_out_and_ticking_inside_ends_the_run_there() {
        // given: a run of sections
        let run = Some((2, 6));

        // expect: its first and last are taken out, one inside ends it, and the last one left leaves none
        assert_eq!(ticked(run, 2), Some((3, 6)));
        assert_eq!(ticked(run, 6), Some((2, 5)));
        assert_eq!(ticked(run, 4), Some((2, 4)));
        assert_eq!(ticked(Some((4, 4)), 4), None);
    }

    fn outlined(section: &str, depth: u8, scenes: &[&str]) -> OutlinedSection {
        OutlinedSection {
            section: SectionId::from(section.to_owned()),
            depth,
            title: section.to_owned(),
            scenes: scenes
                .iter()
                .map(|scene| SceneId::from((*scene).to_owned()))
                .collect(),
        }
    }

    fn the_work() -> Vec<OutlinedSection> {
        vec![
            outlined("part_one", 0, &["dawn"]),
            outlined("chapter_one", 1, &["road", "inn"]),
            outlined("chapter_two", 1, &[]),
            outlined("scene_deep", 2, &["cellar"]),
            outlined("part_two", 0, &["dusk"]),
        ]
    }

    #[test]
    fn a_section_stands_for_itself_and_the_sections_under_it() {
        // given: a work of parts and chapters
        let work = the_work();

        // when: the run of a part, of a chapter with one under it, and of the last part is asked
        let part = run_of_section(&work, &SectionId::from("part_one".to_owned()));
        let chapter = run_of_section(&work, &SectionId::from("chapter_two".to_owned()));
        let last = run_of_section(&work, &SectionId::from("part_two".to_owned()));

        // then: each reaches to the last section under it, and no further
        assert_eq!(part, Some((0, 3)));
        assert_eq!(chapter, Some((2, 3)));
        assert_eq!(last, Some((4, 4)));
    }

    #[test]
    fn a_scene_stands_for_its_place_among_all_scenes_and_one_not_in_the_work_for_none() {
        // given: a work of parts and chapters
        let work = the_work();

        // when: the run of a scene in a later section, and of one outside the work, is asked
        let cellar = run_of_scene(&work, &SceneId::from("cellar".to_owned()));
        let loose = run_of_scene(&work, &SceneId::from("loose".to_owned()));
        let gone = run_of_section(&work, &SectionId::from("gone".to_owned()));

        // then: the scene is counted across the sections before it, and what is not there stands for nothing
        assert_eq!(cellar, Some((3, 3)));
        assert_eq!(loose, None);
        assert_eq!(gone, None);
    }

    #[test]
    fn days_are_counted_on_from_where_a_time_stands_or_from_now_once_it_has_passed() {
        // given: a copy open for ten more days, and one closed ten days ago, each deleted in sixty
        let deleted = Some(NOW + Duration::days(60));
        let open = (Some(NOW + Duration::days(10)), deleted);
        let closed = (Some(NOW - Duration::days(10)), deleted);

        // when: each is opened for 30 days more
        let (still_open, _) = extended(TimesToExtend {
            now: NOW,
            here: UtcOffset::UTC,
            stands: open,
            open: Extending::Days(30),
            kept: Extending::AsItIs,
        });
        let (open_again, _) = extended(TimesToExtend {
            now: NOW,
            here: UtcOffset::UTC,
            stands: closed,
            open: Extending::Days(30),
            kept: Extending::AsItIs,
        });

        // then: the open one runs on from its end, the closed one from now
        assert_eq!(still_open, Some(NOW + Duration::days(40)));
        assert_eq!(open_again, Some(NOW + Duration::days(30)));
    }

    #[test]
    fn a_day_earlier_than_where_a_time_stands_is_not_taken() {
        // given: a copy deleted in sixty days
        let stands = (
            Some(NOW + Duration::days(10)),
            Some(NOW + Duration::days(60)),
        );

        // when: it is to be deleted on a day before that
        let (_, deleted_on) = extended(TimesToExtend {
            now: NOW,
            here: UtcOffset::UTC,
            stands,
            open: Extending::AsItIs,
            kept: Extending::Until(date!(2026 - 11 - 20)),
        });

        // then: it is deleted when it was to be, not earlier
        assert_eq!(deleted_on, Some(NOW + Duration::days(60)));
    }

    #[test]
    fn a_time_with_no_end_stays_so() {
        // given: a copy open with no end and kept for good
        let endless = (None, None);

        // when: it is given an end
        let moved = extended(TimesToExtend {
            now: NOW,
            here: UtcOffset::UTC,
            stands: endless,
            open: Extending::Days(7),
            kept: Extending::Days(90),
        });

        // then: it keeps having none, as an end would cut it short
        assert_eq!(moved, (None, None));
    }

    #[test]
    fn an_extended_copy_still_never_stays_open_beyond_its_deletion() {
        // given: a copy open for ten more days and deleted in twenty
        let stands = (
            Some(NOW + Duration::days(10)),
            Some(NOW + Duration::days(20)),
        );

        // when: it is opened with no end, its deletion left as it is
        let (open_until, deleted_on) = extended(TimesToExtend {
            now: NOW,
            here: UtcOffset::UTC,
            stands,
            open: Extending::NoEnd,
            kept: Extending::AsItIs,
        });

        // then: it closes when it is deleted
        assert_eq!(open_until, deleted_on);
        assert_eq!(deleted_on, Some(NOW + Duration::days(20)));
    }
}
