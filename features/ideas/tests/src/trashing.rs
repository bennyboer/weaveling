use std::fmt::Debug;
use std::sync::Arc;

use clock::{Clock, FixedClock};
use eventsourcing::{Agent, ServiceError};
use ideas_core::{IdeaError, IdeasCore, IdeasError, KIND};
use time::{Duration, OffsetDateTime};
use trash_keeping::{KEPT_IN_THE_TRASH_FOR, Purge, Trash, Trashed};

use crate::wiring;
use crate::wiring::Wired;

struct Bench {
    wired: Wired,
    clock: Arc<FixedClock>,
}

fn bench() -> Bench {
    let clock = Arc::new(FixedClock::new(clock::at(1_000)));

    Bench {
        wired: wiring::a_workbench(clock.clone()),
        clock,
    }
}

fn refused_as(outcome: Result<impl Debug, IdeasError>, expected: IdeaError) {
    match outcome {
        Err(IdeasError::Events(ServiceError::Refused(refusal))) => assert_eq!(refusal, expected),
        other => panic!("expected {expected:?}, got {other:?}"),
    }
}

impl Bench {
    fn ideas(&self) -> &IdeasCore {
        &self.wired.ideas
    }

    async fn an_idea(&self, title: &str) -> String {
        self.ideas()
            .capture("project_1", title, &eventsourcing::an_author())
            .await
            .expect("capturing should succeed")
            .0
            .to_string()
    }

    async fn trashed(&self, id: &str) {
        self.ideas()
            .trash(id, None, &eventsourcing::an_author())
            .await
            .expect("trashing should succeed");
    }

    async fn due_at(&self, at: OffsetDateTime) -> Vec<Trashed> {
        self.wired
            .trash
            .due(at, 1_000)
            .await
            .expect("asking the trash should succeed")
    }

    /// Asserts that the trash holds just the idea, due at the time given and not a moment before.
    async fn assert_holds_just(&self, id: &str, until: OffsetDateTime) {
        assert_eq!(self.due_at(until - Duration::seconds(1)).await, []);
        assert_eq!(self.due_at(until).await, [an_idea_named(id)]);
    }

    async fn assert_empty(&self) {
        assert_eq!(
            self.due_at(self.clock.now() + Duration::days(400)).await,
            []
        );
    }
}

fn an_idea_named(id: &str) -> Trashed {
    Trashed {
        kind: KIND.as_str().to_owned(),
        id: id.to_owned(),
    }
}

#[tokio::test]
async fn a_deleted_idea_goes_into_the_trash_for_thirty_days() {
    // given: an idea
    let bench = bench();
    let id = bench.an_idea("The Loom").await;

    // when: it is deleted
    bench.trashed(&id).await;

    // then: it lies in the trash, due once thirty days are over
    bench
        .assert_holds_just(&id, bench.clock.now() + KEPT_IN_THE_TRASH_FOR)
        .await;
}

#[tokio::test]
async fn an_idea_in_the_trash_is_neither_read_nor_changed() {
    // given: an idea in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    bench.trashed(&id).await;

    // then: reading it is refused as in the trash
    refused_as(
        bench.ideas().read(&id, &eventsourcing::an_author()).await,
        IdeaError::Trashed,
    );
    // and: so is retitling it
    refused_as(
        bench
            .ideas()
            .retitle(&id, "Too late", None, &eventsourcing::an_author())
            .await,
        IdeaError::Trashed,
    );
}

#[tokio::test]
async fn deleting_an_idea_twice_keeps_it_until_the_first_time_was_over() {
    // given: an idea deleted
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    bench.trashed(&id).await;
    let until = bench.clock.now() + KEPT_IN_THE_TRASH_FOR;

    // when: it is deleted again a day later
    bench.clock.set(bench.clock.now() + Duration::days(1));
    bench.trashed(&id).await;

    // then: it stays until the first time was over
    bench.assert_holds_just(&id, until).await;
}

#[tokio::test]
async fn deleting_an_idea_again_from_the_version_seen_before_is_harmless() {
    // given: an idea deleted from the version its author saw
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    let seen = bench
        .ideas()
        .read(&id, &eventsourcing::an_author())
        .await
        .expect("reading should succeed")
        .version;
    bench
        .ideas()
        .trash(&id, Some(seen), &eventsourcing::an_author())
        .await
        .expect("trashing should succeed");
    let until = bench.clock.now() + KEPT_IN_THE_TRASH_FOR;

    // when: it is deleted again from that same version, as a second tab would
    bench
        .ideas()
        .trash(&id, Some(seen), &eventsourcing::an_author())
        .await
        .expect("deleting again is not a failure");

    // then: it stays until the first time was over
    bench.assert_holds_just(&id, until).await;
}

#[tokio::test]
async fn an_idea_in_the_trash_deleted_with_its_project_leaves_the_trash() {
    // given: an idea in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    bench.trashed(&id).await;

    // when: it is deleted as its project is swept
    bench
        .ideas()
        .delete(&id, None, &Agent::System)
        .await
        .expect("deleting should succeed");

    // then: the trash is empty
    bench.assert_empty().await;
}

#[tokio::test]
async fn a_restored_idea_leaves_the_trash_and_takes_changes_again() {
    // given: an idea in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    bench.trashed(&id).await;

    // when: it is restored
    bench
        .ideas()
        .restore(&id, &eventsourcing::an_author())
        .await
        .expect("restoring should succeed");

    // then: the trash is empty
    bench.assert_empty().await;
    // and: it reads and retitles again
    let retitled = bench
        .ideas()
        .retitle(&id, "The Silent Loom", None, &eventsourcing::an_author())
        .await
        .expect("retitling should succeed");
    assert_eq!(retitled.state.title().as_str(), "The Silent Loom");
}

#[tokio::test]
async fn an_idea_not_in_the_trash_cannot_be_restored() {
    // given: an idea not in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;

    // then: restoring it is refused
    refused_as(
        bench
            .ideas()
            .restore(&id, &eventsourcing::an_author())
            .await,
        IdeaError::NotTrashed,
    );
}

#[tokio::test]
async fn an_idea_is_deleted_only_from_the_version_its_author_saw() {
    // given: an idea retitled since its author saw it
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    let seen = bench
        .ideas()
        .read(&id, &eventsourcing::an_author())
        .await
        .expect("reading should succeed")
        .version;
    bench
        .ideas()
        .retitle(&id, "Changed meanwhile", None, &eventsourcing::an_author())
        .await
        .expect("retitling should succeed");

    // when: it is deleted from the version seen
    let deleted = bench
        .ideas()
        .trash(&id, Some(seen), &eventsourcing::an_author())
        .await;

    // then: the deleting is refused
    assert!(deleted.is_err(), "a change from a stale version is refused");
    // and: nothing went into the trash
    bench.assert_empty().await;
}

#[tokio::test]
async fn an_idea_purged_from_the_trash_is_deleted_for_good() {
    // given: an idea in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;
    bench.trashed(&id).await;

    // when: it is purged at once
    bench
        .ideas()
        .purge_now(&id, &eventsourcing::an_author())
        .await
        .expect("purging should succeed");

    // then: it has left the trash
    bench.assert_empty().await;
    // and: it can no longer be restored
    refused_as(
        bench
            .ideas()
            .restore(&id, &eventsourcing::an_author())
            .await,
        IdeaError::Deleted,
    );
}

#[tokio::test]
async fn only_an_idea_in_the_trash_can_be_purged_at_once() {
    // given: an idea not in the trash
    let bench = bench();
    let id = bench.an_idea("The Loom").await;

    // then: purging it is refused
    refused_as(
        bench
            .ideas()
            .purge_now(&id, &eventsourcing::an_author())
            .await,
        IdeaError::NotTrashed,
    );
}

#[tokio::test]
async fn an_idea_due_is_purged_and_one_already_swept_or_restored_counts_as_done() {
    // given: an idea in the trash
    let bench = bench();
    let due = bench.an_idea("Due").await;
    bench.trashed(&due).await;
    // and: one deleted with its project while in the trash
    let swept = bench.an_idea("Swept").await;
    bench.trashed(&swept).await;
    bench
        .ideas()
        .delete(&swept, None, &Agent::System)
        .await
        .expect("sweeping should succeed");
    // and: one restored meanwhile
    let restored = bench.an_idea("Restored").await;
    bench.trashed(&restored).await;
    bench
        .ideas()
        .restore(&restored, &eventsourcing::an_author())
        .await
        .expect("restoring should succeed");

    // when: their time is over, and each is purged
    bench.clock.set(bench.clock.now() + KEPT_IN_THE_TRASH_FOR);
    for id in [&due, &swept, &restored] {
        bench
            .ideas()
            .purge(id)
            .await
            .expect("purging should succeed");
    }

    // then: the trash is empty
    bench.assert_empty().await;
    // and: the one due is deleted
    refused_as(
        bench
            .ideas()
            .retitle(&due, "Too late", None, &eventsourcing::an_author())
            .await,
        IdeaError::Deleted,
    );
    // and: the one restored is left alone
    bench
        .ideas()
        .read(&restored, &eventsourcing::an_author())
        .await
        .expect("a restored idea stays");
}

#[tokio::test]
async fn an_idea_put_into_the_trash_again_after_it_fell_due_is_not_purged() {
    // given: an idea whose time in the trash is over
    let bench = bench();
    let id = bench.an_idea("Again").await;
    bench.trashed(&id).await;
    bench.clock.set(bench.clock.now() + KEPT_IN_THE_TRASH_FOR);
    // and: restored and put into the trash again before the chore came to it
    bench
        .ideas()
        .restore(&id, &eventsourcing::an_author())
        .await
        .expect("restoring should succeed");
    bench.trashed(&id).await;

    // when: the chore purges it, as it was due when the chore looked
    bench
        .ideas()
        .purge(&id)
        .await
        .expect("purging should succeed");

    // then: it stays in the trash until its new time is over
    bench
        .assert_holds_just(&id, bench.clock.now() + KEPT_IN_THE_TRASH_FOR)
        .await;
    bench
        .ideas()
        .restore(&id, &eventsourcing::an_author())
        .await
        .expect("it can still be restored");
}

#[tokio::test]
async fn the_chore_purges_an_idea_once_its_thirty_days_are_over() {
    // given: an idea in the trash, and one deleted a day later
    let bench = bench();
    let due = bench.an_idea("Due").await;
    bench.trashed(&due).await;
    bench.clock.set(bench.clock.now() + Duration::days(1));
    let later = bench.an_idea("Later").await;
    bench.trashed(&later).await;

    // when: the chore comes round once the first one's thirty days are over
    bench
        .clock
        .set(bench.clock.now() + KEPT_IN_THE_TRASH_FOR - Duration::days(1));
    let purged = bench
        .wired
        .purging
        .carry_out()
        .await
        .expect("purging should succeed");

    // then: only the one due is purged
    assert_eq!(purged, 1);
    bench
        .assert_holds_just(&later, bench.clock.now() + Duration::days(1))
        .await;
    // and: it is deleted
    refused_as(
        bench
            .ideas()
            .restore(&due, &eventsourcing::an_author())
            .await,
        IdeaError::Deleted,
    );
}

#[tokio::test]
async fn the_ideas_purge_refuses_a_kind_the_ideas_do_not_keep() {
    // given: the ideas' core
    let bench = bench();

    // when: something of another kind falls due to it
    let purged = bench
        .ideas()
        .purge_due(&Trashed {
            kind: "scene".to_owned(),
            id: "scene_1".to_owned(),
        })
        .await;

    // then: it is refused
    assert!(
        purged.is_err(),
        "a feature purges only what its own trash keeps"
    );
}
