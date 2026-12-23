use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::oneshot;

use crate::{Instant, Tasks, Unfinished};

#[tokio::test]
async fn a_task_answers_what_its_future_gave() {
    // when: a task is spawned
    let task = crate::spawn(async { 7 });

    // then: awaiting it gives its future's answer
    assert_eq!(task.await, Ok(7));
}

#[tokio::test]
async fn an_aborted_task_ends_unfinished() {
    // given: a task that waits for ever
    let task = crate::spawn(std::future::pending::<()>());

    // when: it is aborted by its handle
    task.abort_handle().abort();

    // then: it ends without its answer
    assert_eq!(task.await, Err(Unfinished));
}

#[tokio::test]
async fn a_task_dropped_runs_on() {
    // given: a task told when to finish
    let (finish, finishing) = oneshot::channel::<()>();
    let (finished, done) = oneshot::channel();
    let task = crate::spawn(async move {
        _ = finishing.await;
        _ = finished.send(());
    });

    // when: its handle is dropped, and then it is told to finish
    drop(task);
    _ = finish.send(());

    // then: it still finishes
    assert_eq!(done.await, Ok(()));
}

#[tokio::test]
async fn tasks_run_together_give_every_answer() {
    // given: three tasks run together
    let mut tasks = Tasks::new();
    for answer in [1, 2, 3] {
        tasks.spawn(async move { answer });
    }

    // when: every answer is joined
    let mut answers = Vec::new();
    while let Some(answer) = tasks.join_next().await {
        answers.push(answer.expect("no task is aborted"));
    }

    // then: each was given once
    answers.sort_unstable();
    assert_eq!(answers, vec![1, 2, 3]);
}

#[tokio::test]
async fn tasks_dropped_are_aborted() {
    // given: a task among others that would note it ran to its end
    let ran_out = Arc::new(AtomicBool::new(false));
    let mut tasks = Tasks::new();
    let noting = ran_out.clone();
    tasks.spawn(async move {
        crate::sleep(Duration::from_millis(50)).await;
        noting.store(true, Ordering::Release);
    });

    // when: the tasks are dropped before it ends
    drop(tasks);
    crate::sleep(Duration::from_millis(100)).await;

    // then: it never ran to its end
    assert!(!ran_out.load(Ordering::Acquire));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_done_aside_answers_what_it_gave() {
    // expect: the work's answer
    assert_eq!(crate::aside(|| 6 * 7).await, Ok(42));
}

#[tokio::test(start_paused = true)]
async fn an_interval_ticks_at_once_and_then_each_period() {
    // given: an interval of a second, started now
    let started = Instant::now();
    let mut ticks = crate::interval(Duration::from_secs(1));

    // when: it ticks three times
    let ticked = [ticks.tick().await, ticks.tick().await, ticks.tick().await];

    // then: first at once, then a second apart
    assert_eq!(
        ticked.map(|at| at - started),
        [
            Duration::ZERO,
            Duration::from_secs(1),
            Duration::from_secs(2)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn sleeping_waits_as_long_as_asked() {
    // given: the moment before
    let before = Instant::now();

    // when: it sleeps for five seconds
    crate::sleep(Duration::from_secs(5)).await;

    // then: five seconds went by
    assert!(Instant::now() - before >= Duration::from_secs(5));
}
