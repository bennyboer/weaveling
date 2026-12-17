use axum::http::StatusCode;
use feedback_contract::{WatchingDTO, refused};

use crate::support::{READING_COPY, as_, as_guest, feedback, refusal};

#[tokio::test]
async fn a_member_asks_whether_they_watch_a_copy_and_starts_and_stops_watching_it() {
    // given: the feedback, and bea, a reader of the loom
    let feedback = feedback().await;
    let bea = as_(&feedback, "account_bea");
    let at = format!("/feedback/watching?subject=reading_copy:{READING_COPY}");

    // when: she asks whether she watches the copy
    let asked = bea.get(&at).await;

    // then: she is told whether she does
    asked.assert_status_ok();
    assert_eq!(asked.json::<WatchingDTO>(), WatchingDTO { watching: false });

    // when: she starts watching it, and stops again
    let started = bea.put(&at).await;
    let stopped = bea.delete(&at).await;

    // then: both are taken, answering nothing
    started.assert_status(StatusCode::NO_CONTENT);
    stopped.assert_status(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn watching_is_asked_of_one_subject_at_a_time_and_only_one_feedback_is_given_on() {
    // given: the feedback, and bea, a reader of the loom
    let feedback = feedback().await;
    let bea = as_(&feedback, "account_bea");

    for asked in [
        "/feedback/watching",
        "/feedback/watching?subject=character:mira",
        "/feedback/watching?subject=reading_copy:copy_loom,reading_copy:copy_other",
    ] {
        // when: watching is asked of no subject, one feedback is not given on, or two
        let answered = bea.get(asked).await;

        // then: it is refused as no subject feedback knows
        answered.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(refusal(&answered), refused::SUBJECT_UNKNOWN, "{asked}");
    }
}

#[tokio::test]
async fn a_guest_watches_nothing() {
    // given: the feedback, and priya, a guest
    let feedback = feedback().await;
    let priya = as_guest(&feedback, "guest_priya");

    // when: she asks to watch the copy
    let asked = priya
        .put(&format!(
            "/feedback/watching?subject=reading_copy:{READING_COPY}"
        ))
        .await;

    // then: it is not there for her
    assert!(asked.status_code().is_client_error());
}
