use axum::http::StatusCode;
use std::str::FromStr;
use std::sync::Arc;

use access::{HearsAccess, Role};
use comments_contract::{WatchingDTO, refused};
use comments_core::{CommentId, ReadingCopyLink, Subject};
use comments_messaging::WatchReadingCopiesMadeListener;
use eventsourcing::{AccountId, Agent, Version};
use inbox::{InMemoryInbox, Inboxed};
use members_contract::REMOVED;
use messaging::Listener;
use readings_contract::MADE;
use serde_json::json;
use transactions::InMemoryTransactions;

use crate::support;
use crate::support::{CLOSING_COPY, READING_COPY};
use crate::wiring;
use crate::wiring::Fed;

fn watching_the_copy() -> String {
    format!("/comments/watching?subject=reading_copy:{READING_COPY}")
}

async fn watches(server: &axum_test::TestServer) -> bool {
    let asked = server.get(&watching_the_copy()).await;
    asked.assert_status_ok();

    asked.json::<WatchingDTO>().watching
}

#[tokio::test]
async fn a_member_starts_watching_a_copy_and_stops_again() {
    // given: the comments, and bea, a reader of the loom, who does not watch its copy
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    assert!(!watches(&bea).await);

    // when: she starts watching it
    let started = bea.put(&watching_the_copy()).await;

    // then: it is taken, and she watches it
    started.assert_status(StatusCode::NO_CONTENT);
    assert!(watches(&bea).await);

    // when: she stops
    let stopped = bea.delete(&watching_the_copy()).await;

    // then: it is taken, and she watches it no more
    stopped.assert_status(StatusCode::NO_CONTENT);
    assert!(!watches(&bea).await);
}

#[tokio::test]
async fn the_list_of_who_watches_a_copy_follows_once_the_changes_are_heard() {
    // given: the comments, and bea and otto, members of the loom
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    let otto = support::as_(&comments, "account_otto");
    let the_copy = Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY));

    // when: both start watching the copy, and bea stops again
    bea.put(&watching_the_copy()).await;
    otto.put(&watching_the_copy()).await;
    bea.delete(&watching_the_copy()).await;
    comments.settle().await;

    // then: the list holds otto alone as watching it
    let watchers = comments
        .watchers()
        .watchers_of(&the_copy)
        .await
        .expect("asking should succeed");
    assert_eq!(watchers, [AccountId::from("account_otto")]);
}

#[tokio::test]
async fn watching_twice_or_stopping_what_is_not_watched_changes_nothing() {
    // given: the comments, and bea, who watches the copy
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    bea.put(&watching_the_copy()).await;

    // when: she watches it again
    bea.put(&watching_the_copy())
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: she still watches it
    assert!(watches(&bea).await);

    // when: otto stops watching it, never having watched it
    let otto = support::as_(&comments, "account_otto");
    otto.delete(&watching_the_copy())
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: he does not watch it, and bea still does
    assert!(!watches(&otto).await);
    assert!(watches(&bea).await);
}

#[tokio::test]
async fn a_copy_is_watched_only_by_members_of_its_project_and_only_once_comments_knows_it() {
    // given: the comments, zed, who is no member of the loom, and bea, who is
    let comments = wiring::a_workbench().await;
    let zed = support::as_(&comments, "account_zed");
    let bea = support::as_(&comments, "account_bea");

    // when: zed asks to watch the loom's copy
    let by_zed = zed.put(&watching_the_copy()).await;

    // then: it is not there for him
    by_zed.assert_status(StatusCode::NOT_FOUND);

    // when: bea asks to watch a copy the comments never heard of
    let unheard = bea
        .put("/comments/watching?subject=reading_copy:copy_unheard")
        .await;

    // then: it is not there either
    unheard.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn watching_is_asked_of_one_subject_at_a_time_and_only_one_comments_is_given_on() {
    // given: the comments, and bea, a reader of the loom
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");

    for asked in [
        "/comments/watching",
        "/comments/watching?subject=character:mira",
        "/comments/watching?subject=reading_copy:copy_loom,reading_copy:copy_other",
    ] {
        // when: watching is asked of no subject, one comments are not given on, or two
        let answered = bea.get(asked).await;

        // then: it is refused as no subject comments knows
        answered.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(
            support::refusal(&answered),
            refused::SUBJECT_UNKNOWN,
            "{asked}"
        );
    }
}

fn watched_among_the_copies() -> String {
    format!("/comments/watched?subjects=reading_copy:{CLOSING_COPY},reading_copy:{READING_COPY}")
}

#[tokio::test]
async fn a_member_is_told_which_of_the_copies_asked_she_watches() {
    // given: the comments, and bea, a reader of the loom, who watches one of its two copies
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    bea.put(&watching_the_copy()).await;

    // when: she asks which of both copies she watches
    let asked = bea.get(&watched_among_the_copies()).await;

    // then: she is told the one she watches, as `subjects=` names it
    asked.assert_status_ok();
    assert_eq!(
        asked.json::<Vec<String>>(),
        [format!("reading_copy:{READING_COPY}")]
    );
}

#[tokio::test]
async fn which_copies_are_watched_is_told_only_to_members_of_their_project() {
    // given: the comments, and zed, who is no member of the loom
    let comments = wiring::a_workbench().await;
    let zed = support::as_(&comments, "account_zed");

    // when: zed asks which of the loom's copies he watches
    let asked = zed.get(&watched_among_the_copies()).await;

    // then: they are not there for him
    asked.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_guest_watches_nothing() {
    // given: the comments, and priya, a guest
    let comments = wiring::a_workbench().await;
    let priya = support::as_guest(&comments, "guest_priya");

    // when: she asks to watch the copy
    let asked = priya.put(&watching_the_copy()).await;

    // then: it is not there for her
    assert!(asked.status_code().is_client_error());
}

/// The readings telling that the copy was made, by whom.
fn the_copy_made_by(maker: &Agent) -> messaging::Message {
    a_copy_made_by(READING_COPY, maker)
}

/// The readings telling that a copy was made, by whom.
fn a_copy_made_by(copy: &str, maker: &Agent) -> messaging::Message {
    eventpublishing::published_in_context(
        MADE,
        "reading-copy",
        copy,
        1,
        json!({
            "version": 0,
            "name": "MADE",
            "copy_name": "For Lena",
            "extent": { "kind": "work" },
            "open_until": null,
            "deleted_on": null,
        }),
        json!({ "project": "project_loom" }),
        maker,
        clock::at(1_700_000_000),
    )
}

async fn heard(comments: &Fed, message: &messaging::Message) {
    watching_the_made(comments)
        .handle(message)
        .await
        .expect("a copy made is taken in");
}

fn watching_the_made(comments: &Fed) -> Inboxed<WatchReadingCopiesMadeListener> {
    Inboxed::new(
        WatchReadingCopiesMadeListener::new((**comments).clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(1_700_000_000),
        )))),
    )
}

async fn watchers_of(comments: &Fed, copy: &str) -> Vec<AccountId> {
    comments.settle().await;

    comments
        .watchers()
        .watchers_of(&Subject::ReadingCopy(ReadingCopyLink::from(copy)))
        .await
        .expect("asking should succeed")
}

#[tokio::test]
async fn a_copy_whose_making_is_heard_before_the_copy_is_watched_once_it_is_known() {
    // given: the comments, not knowing the new copy yet
    let comments = wiring::a_workbench().await;
    let listener = watching_the_made(&comments);
    let made = a_copy_made_by("copy_new", &Agent::Account(AccountId::from("account_otto")));

    // when: the readings tell that otto made it
    let refused = listener.handle(&made).await;

    // then: it is refused, to be tried again
    assert!(
        refused.is_err(),
        "a copy not known yet has no project to end the watch with when its maker leaves"
    );
    assert!(watchers_of(&comments, "copy_new").await.is_empty());

    // when: the copy is heard of, and its making is tried again
    comments.heard_of("copy_new", "project_loom", None).await;
    listener
        .handle(&made)
        .await
        .expect("a copy made is taken in once it is known");

    // then: otto watches it
    assert_eq!(
        watchers_of(&comments, "copy_new").await,
        [AccountId::from("account_otto")]
    );
}

#[tokio::test]
async fn a_maker_removed_before_the_copy_is_known_watches_nothing() {
    // given: the comments, not knowing bea's new copy yet
    let comments = wiring::a_workbench().await;
    let listener = watching_the_made(&comments);
    let made = a_copy_made_by("copy_new", &Agent::Account(AccountId::from("account_bea")));
    assert!(listener.handle(&made).await.is_err());

    // when: bea is removed from the loom, and then the copy is heard of and its making tried again
    comments.told(&bea_removed_from_the_loom()).await;
    comments.heard_of("copy_new", "project_loom", None).await;
    listener
        .handle(&made)
        .await
        .expect("a copy made is taken in once it is known");

    // then: nobody watches it, as nothing would end her watch any more
    assert!(watchers_of(&comments, "copy_new").await.is_empty());
}

#[tokio::test]
async fn whoever_made_a_copy_watches_it_from_the_start() {
    // given: the comments, and otto, an author of the loom, watching nothing
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    assert!(!watches(&otto).await);

    // when: the readings tell that he made the copy
    heard(
        &comments,
        &the_copy_made_by(&Agent::Account(AccountId::from("account_otto"))),
    )
    .await;

    // then: he watches it, and nobody else does
    assert!(watches(&otto).await);
    assert!(!watches(&support::as_(&comments, "account_bea")).await);
}

#[tokio::test]
async fn a_copy_made_and_deleted_before_its_making_is_heard_is_watched_by_nobody() {
    // given: the comments, and the copy swept as deleted before its making is heard
    let comments = wiring::a_workbench().await;
    comments
        .forget_reading_copy(
            None,
            &ReadingCopyLink::from(READING_COPY),
            clock::at(1_700_000_000),
        )
        .await
        .expect("forgetting should succeed");
    comments
        .sweep_reading_copy(&ReadingCopyLink::from(READING_COPY))
        .await
        .expect("sweeping should succeed");

    // when: the readings tell that otto made it
    heard(
        &comments,
        &the_copy_made_by(&Agent::Account(AccountId::from("account_otto"))),
    )
    .await;

    // then: nobody watches it, as nothing would end the watch
    assert!(watchers_of_the_copy(&comments).await.is_empty());
}

#[tokio::test]
async fn a_thread_deleted_before_a_piece_in_it_is_heard_is_watched_by_nobody() {
    // given: the comments, and bea's comment, deleted for good
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    let comment =
        support::drafted(&bea, support::a_passage(), support::saying("Which boats?")).await;
    support::submitting_on(&bea, READING_COPY).await;
    support::deleted_for_good(&bea, &comment.id).await;
    let thread = CommentId::from_str(&comment.id).expect("an id the comments gave");

    // when: her watching its thread is asked for only now, as a late submission would
    comments
        .watch_thread_written_in(None, thread, &AccountId::from("account_bea"))
        .await
        .expect("a thread gone is passed by");
    comments.settle().await;

    // then: nobody watches the thread, as nothing would end the watch
    let watchers = comments
        .watchers()
        .watchers_of(&Subject::Comment(thread))
        .await
        .expect("asking should succeed");
    assert!(watchers.is_empty());
}

#[tokio::test]
async fn a_copy_made_by_no_account_is_watched_by_nobody() {
    // given: the comments
    let comments = wiring::a_workbench().await;

    // when: the readings tell that the system made the copy
    heard(&comments, &the_copy_made_by(&Agent::System)).await;
    comments.settle().await;

    // then: nobody watches it
    let the_copy = Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY));
    let watchers = comments
        .watchers()
        .watchers_of(&the_copy)
        .await
        .expect("asking should succeed");
    assert!(watchers.is_empty());
}

#[tokio::test]
async fn a_copy_swept_once_deleted_is_watched_by_nobody_any_more() {
    // given: the comments, and bea and otto watching the copy
    let comments = wiring::a_workbench().await;
    for account in ["account_bea", "account_otto"] {
        support::as_(&comments, account)
            .put(&watching_the_copy())
            .await;
    }
    comments.settle().await;

    // when: the copy is swept, as it is once deleted
    comments
        .sweep_reading_copy(&ReadingCopyLink::from(READING_COPY))
        .await
        .expect("sweeping should succeed");
    comments.settle().await;

    // then: nobody watches it any more
    let the_copy = Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY));
    let watchers = comments
        .watchers()
        .watchers_of(&the_copy)
        .await
        .expect("asking should succeed");
    assert!(watchers.is_empty());
}

/// The members telling that bea was removed from the loom.
fn bea_removed_from_the_loom() -> messaging::Message {
    eventpublishing::published(
        REMOVED,
        "members",
        "project_loom",
        5,
        json!({ "version": 4, "name": "REMOVED", "account": "account_bea" }),
        &Agent::Account(AccountId::from("account_ada")),
        clock::at(1_700_000_000),
    )
}

async fn watchers_of_the_copy(comments: &Fed) -> Vec<AccountId> {
    comments.settle().await;
    let mut watchers = comments
        .watchers()
        .watchers_of(&Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY)))
        .await
        .expect("asking should succeed");
    watchers.sort_by_key(ToString::to_string);

    watchers
}

#[tokio::test]
async fn a_member_removed_from_a_project_watches_nothing_in_it_any_more() {
    // given: the comments, and bea and otto watching the loom's copy
    let comments = wiring::a_workbench().await;
    support::as_(&comments, "account_bea")
        .put(&watching_the_copy())
        .await;
    support::as_(&comments, "account_otto")
        .put(&watching_the_copy())
        .await;

    // when: the members tell that bea was removed from the loom
    comments.told(&bea_removed_from_the_loom()).await;

    // then: she watches the copy no more, and otto still does
    assert_eq!(
        watchers_of_the_copy(&comments).await,
        [AccountId::from("account_otto")]
    );
}

#[tokio::test]
async fn a_removal_heard_after_joining_again_leaves_the_watches_as_they_are() {
    // given: the comments, and bea, who joined the loom again at 6, watching its copy
    let comments = wiring::a_workbench().await;
    comments
        .remember_role(
            None,
            "project_loom",
            &AccountId::from("account_bea"),
            Version::of(6),
            Some(Role::Reader),
        )
        .await
        .expect("a role is remembered");
    let bea = support::as_(&comments, "account_bea");
    bea.put(&watching_the_copy()).await;

    // when: her removal at 5 is heard only now
    comments.told(&bea_removed_from_the_loom()).await;

    // then: she still watches the copy
    assert!(watches(&bea).await);
}

#[tokio::test]
async fn a_deleted_account_watches_nothing_and_is_listed_nowhere() {
    // given: the comments, and bea and otto watching the loom's copy
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    bea.put(&watching_the_copy()).await;
    support::as_(&comments, "account_otto")
        .put(&watching_the_copy())
        .await;
    comments.settle().await;

    // when: bea's account is deleted
    comments
        .forget_watches_of(None, &AccountId::from("account_bea"))
        .await
        .expect("forgetting should succeed");

    // then: nothing she watched is kept, and otto still watches the copy
    assert!(!watches(&bea).await);
    assert_eq!(
        watchers_of_the_copy(&comments).await,
        [AccountId::from("account_otto")]
    );
}
