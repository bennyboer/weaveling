use std::sync::Arc;
use std::time::Duration;

use chores::{ChoreLeases, InMemoryChoreLeases};
use clock::SystemClock;
use messaging::{Listener, Publisher};
use time::OffsetDateTime;

use crate::filling::{Filled, Told};
use crate::testing::{Bench, Hearing};
use crate::{FillingAlarm, JetStreamConsumer};

const AN_HOUR: Duration = Duration::from_secs(60 * 60);

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

async fn told(filled: &Filled, leases: &dyn ChoreLeases, now: OffsetDateTime) -> Told {
    crate::filling::told(filled, leases, now)
        .await
        .expect("the leases can be reached")
}

fn alarm_on(bench: &Bench) -> FillingAlarm {
    FillingAlarm::new(
        bench.jetstream.clone(),
        Arc::new(InMemoryChoreLeases::new()),
        Arc::new(SystemClock),
    )
}

fn filled(percent: u64) -> Filled {
    Filled {
        bytes: percent * 10,
        limit: 1_000,
    }
}

async fn limited(bench: &Bench, max_bytes: u64) {
    bench
        .jetstream
        .clone()
        .limited_to(max_bytes)
        .declare()
        .await
        .expect("the stream should take its new limit");
}

async fn hearing_and_not_taking(bench: &Bench, listeners: &[&Arc<Hearing>]) {
    JetStreamConsumer::new(
        bench.jetstream.clone(),
        listeners
            .iter()
            .map(|listener| Arc::clone(listener) as Arc<dyn Listener>)
            .collect(),
        Arc::new(SystemClock),
    )
    .declare()
    .await
    .expect("the consumers should be declarable");
}

#[tokio::test]
async fn the_alarm_is_raised_once_the_stream_is_filled_past_its_share() {
    // given: an alarm not raised
    let leases = InMemoryChoreLeases::new();

    // when: the stream is filled to exactly the share, then past it
    let at_the_share = told(&filled(80), &leases, at(0)).await;
    let past_it = told(&filled(81), &leases, at(0)).await;

    // then: only past the share is the alarm raised
    assert_eq!((at_the_share, past_it), (Told::Nothing, Told::Raised));
}

#[tokio::test]
async fn the_alarm_is_raised_again_only_after_a_while() {
    // given: an alarm raised
    let leases = InMemoryChoreLeases::new();
    told(&filled(90), &leases, at(0)).await;
    let an_hour = AN_HOUR.as_secs() as i64;

    // when: the stream stays full for a minute short of the while, then for the whole while
    let soon = told(&filled(95), &leases, at(an_hour - 60)).await;
    let later = told(&filled(95), &leases, at(an_hour)).await;

    // then: it is raised again only after the whole while
    assert_eq!((soon, later), (Told::Nothing, Told::Raised));
}

#[tokio::test]
async fn an_alarm_raised_on_one_instance_is_not_raised_again_on_another() {
    // given: the leases both instances share, and the alarm raised on one
    let leases = InMemoryChoreLeases::new();
    told(&filled(90), &leases, at(0)).await;

    // when: the other looks a minute later
    let elsewhere = told(&filled(90), &leases, at(60)).await;

    // then: it tells nothing
    assert_eq!(elsewhere, Told::Nothing);
}

#[tokio::test]
async fn the_alarm_calms_once_the_stream_has_room_again_even_after_the_while() {
    // given: an alarm raised
    let leases = InMemoryChoreLeases::new();
    told(&filled(90), &leases, at(0)).await;

    // when: the stream empties below the share after the while, and stays there
    let past_the_while = AN_HOUR.as_secs() as i64 + 60;
    let emptied = told(&filled(40), &leases, at(past_the_while)).await;
    let staying = told(&filled(40), &leases, at(past_the_while + 60)).await;

    // then: calming is told once
    assert_eq!((emptied, staying), (Told::Calmed, Told::Nothing));
}

#[tokio::test]
async fn a_stream_without_a_limit_raises_no_alarm() {
    // given: an alarm, and a stream with no limit holding plenty
    let leases = InMemoryChoreLeases::new();
    let unlimited = Filled {
        bytes: 1 << 40,
        limit: 0,
    };

    // when: the alarm looks at it
    let told = told(&unlimited, &leases, at(0)).await;

    // then: nothing is told
    assert_eq!(told, Told::Nothing);
}

#[tokio::test]
async fn a_full_stream_refuses_what_is_published() {
    // given: a small stream, and a listener hearing ideas that takes none of them
    let bench = crate::testing::a_bench().await;
    limited(&bench, 4_096).await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    hearing_and_not_taking(&bench, &[&ideas]).await;

    // when: ideas are published until one is refused
    let publisher = bench.jetstream.publisher();
    let mut refused = None;
    for _ in 0..1_000 {
        if let Err(why) = publisher
            .publish(crate::testing::a_message("idea.captured"))
            .await
        {
            refused = Some(why);
            break;
        }
    }

    // then: one is refused, and the stream holds no more than its limit
    assert!(
        refused.is_some(),
        "a full stream should refuse what is published"
    );
    let filled = alarm_on(&bench)
        .filled()
        .await
        .expect("the stream tells how full it is");
    assert!(
        filled.bytes <= 4_096 && filled.limit == 4_096,
        "the stream should keep to its limit: {filled:?}"
    );
    bench.fixture.cleanup().await;
}

#[tokio::test]
async fn the_fullest_listeners_are_named_first() {
    // given: two listeners that take nothing, one hearing more than the other
    let bench = crate::testing::a_bench().await;
    let ideas = Arc::new(Hearing::of("ideas", &["idea.#"]));
    let scenes = Arc::new(Hearing::of("scenes", &["scene.#"]));
    hearing_and_not_taking(&bench, &[&ideas, &scenes]).await;

    // when: two ideas and a scene are published
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("idea.captured")).await;
    crate::testing::published(&bench, crate::testing::a_message("scene.created")).await;

    // then: the listener holding more is named first, each with how many it holds
    let fullest = alarm_on(&bench)
        .fullest()
        .await
        .expect("the consumers can be listed");
    assert_eq!(fullest, "ideas holds 2, scenes holds 1");
    bench.fixture.cleanup().await;
}
