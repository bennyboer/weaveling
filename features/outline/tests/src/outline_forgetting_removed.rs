use std::sync::Arc;

use clock::FixedClock;
use eventsourcing::{Agent, AggregateId, EventStore, ServiceError, Version};
use outline_core::{
    KIND, OutlineCatalog, OutlineError, OutlineEvent, OutlineId, OutlinesError, REMEMBERED_FOR,
    SectionId, SectionTitle,
};
use time::{Duration, OffsetDateTime};

use crate::wiring;
use crate::wiring::Wired;

const REMOVED_AT: i64 = 1_700_000_000;

/// An outline with a part that stays and a chapter, removed at `REMOVED_AT` and heard of by the catalog.
struct Removed {
    wired: Wired,
    clock: Arc<FixedClock>,
    outline: OutlineId,
    chapter: SectionId,
}

fn a_title(what: &str) -> SectionTitle {
    SectionTitle::new(what).expect("the title should be usable")
}

async fn a_chapter_removed() -> Removed {
    let clock = Arc::new(FixedClock::new(clock::at(REMOVED_AT)));
    let wired = wiring::a_workbench(clock.clone());
    let outline = wired
        .outlines
        .open("project_1", &Agent::Local)
        .await
        .expect("opening should succeed")
        .id;
    let part = wired
        .outlines
        .add(
            &outline.to_string(),
            None,
            None,
            a_title("Part One"),
            None,
            &Agent::Local,
        )
        .await
        .expect("adding should succeed")
        .section;
    let chapter = wired
        .outlines
        .add(
            &outline.to_string(),
            None,
            Some(part),
            a_title("The secret chapter"),
            None,
            &Agent::Local,
        )
        .await
        .expect("adding should succeed")
        .section;
    wired
        .outlines
        .remove(&outline.to_string(), chapter, None, &Agent::Local)
        .await
        .expect("removing should succeed");
    wired.settle().await;

    Removed {
        wired,
        clock,
        outline,
        chapter,
    }
}

impl Removed {
    fn later_by(&self, after: Duration) {
        self.clock.set(clock::at(REMOVED_AT) + after);
    }

    async fn forget(&self) -> u64 {
        self.wired
            .outlines
            .forget_removed_sections(10)
            .await
            .expect("forgetting should succeed")
    }

    async fn restore(&self) -> Result<(), OutlinesError> {
        self.wired
            .outlines
            .restore(&self.outline.to_string(), self.chapter, None, &Agent::Local)
            .await
            .map(|_| ())
    }

    async fn due(&self, by: OffsetDateTime) -> Vec<OutlineId> {
        self.wired
            .catalog
            .removed_by(by, 10)
            .await
            .expect("asking should succeed")
    }

    async fn recorded(&self) -> Vec<OutlineEvent> {
        self.wired
            .store
            .read_from(None, &AggregateId::from(&self.outline), KIND, Version::ZERO)
            .await
            .expect("reading should succeed")
            .into_iter()
            .map(|recorded| recorded.event)
            .collect()
    }
}

fn names_the_chapter(event: &OutlineEvent) -> bool {
    format!("{event:?}").contains("The secret chapter")
}

#[tokio::test]
async fn a_section_removed_30_days_ago_is_forgotten_with_its_title() {
    // given: a chapter removed, the catalog knowing since when
    let removed = a_chapter_removed().await;
    assert_eq!(
        removed.due(clock::at(REMOVED_AT + 1)).await,
        vec![removed.outline]
    );
    // and: its title in the outline's events
    assert!(removed.recorded().await.iter().any(names_the_chapter));

    // when: 30 days later the removed sections are forgotten
    removed.later_by(REMEMBERED_FOR);
    let looked_at = removed.forget().await;

    // then: the outline was looked at
    assert_eq!(looked_at, 1);
    // and: the chapter can no longer be restored
    assert!(matches!(
        removed.restore().await,
        Err(OutlinesError::Events(ServiceError::Refused(
            OutlineError::NotRemoved
        )))
    ));
    // and: no event names it any more
    assert!(
        !removed.recorded().await.iter().any(names_the_chapter),
        "the events are compacted, so the removed chapter's title is gone from them"
    );
    // and: the catalog no longer finds the outline
    assert!(
        removed
            .due(clock::at(REMOVED_AT) + REMEMBERED_FOR * 2)
            .await
            .is_empty()
    );
    // and: the part stays
    let standing = removed
        .wired
        .outlines
        .read(&removed.outline.to_string(), &Agent::Local)
        .await
        .expect("reading should succeed");
    assert_eq!(standing.state.sections().len(), 1);
}

#[tokio::test]
async fn a_section_removed_less_than_30_days_ago_is_kept() {
    // given: a chapter removed
    let removed = a_chapter_removed().await;

    // when: a day short of 30 later the removed sections are forgotten
    removed.later_by(REMEMBERED_FOR - Duration::DAY);
    let looked_at = removed.forget().await;

    // then: no outline was due
    assert_eq!(looked_at, 0);
    // and: the chapter is still restored
    removed.restore().await.expect("restoring should succeed");
}

#[tokio::test]
async fn an_outline_whose_section_came_back_is_mended_in_the_catalog_and_left_as_it_is() {
    // given: a chapter removed and restored
    let removed = a_chapter_removed().await;
    removed.restore().await.expect("restoring should succeed");
    removed.wired.settle().await;
    let before = removed.recorded().await;

    // when: 30 days later the removed sections are forgotten
    removed.later_by(REMEMBERED_FOR);
    removed.forget().await;

    // then: the catalog no longer finds the outline
    assert!(
        removed
            .due(clock::at(REMOVED_AT) + REMEMBERED_FOR * 2)
            .await
            .is_empty()
    );
    // and: its events are as they were
    assert_eq!(removed.recorded().await, before);
}

#[tokio::test]
async fn the_removed_sections_of_a_deleted_project_go_with_its_outline() {
    // given: a chapter removed
    let removed = a_chapter_removed().await;

    // when: its project is deleted, and the outline discarded
    removed
        .wired
        .outlines
        .sweep("project_1")
        .await
        .expect("sweeping should succeed");
    removed.wired.settle().await;

    // then: the catalog no longer finds the outline
    assert!(
        removed
            .due(clock::at(REMOVED_AT) + REMEMBERED_FOR * 2)
            .await
            .is_empty()
    );
    // and: the chapter is not restored
    assert!(matches!(
        removed.restore().await,
        Err(OutlinesError::Events(ServiceError::Refused(
            OutlineError::Discarded
        )))
    ));
    // and: forgetting removed sections 30 days later passes it by
    removed.later_by(REMEMBERED_FOR);
    assert_eq!(removed.forget().await, 0);
}
