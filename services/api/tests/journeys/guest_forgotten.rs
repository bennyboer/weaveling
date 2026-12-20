use axum::http::StatusCode;
use axum::http::header::COOKIE;
use serde_json::{Value, json};

use super::{Backend, Journey, until};

pub async fn a_guest_forgotten_by_their_own_ask_or_by_the_link_in_a_mail_keeps_the_place_of_their_comments_and_not_their_words<
    B: Backend,
>() {
    // given: a reading copy of ada's project
    let journey = Journey::<B>::signed_in("guest-forgotten").await;
    let server = &journey.server;
    let project = journey.project("Forgotten").await;
    let copy = journey.reading_copy(&project).await;
    // and: priya, who joined it through a link for anyone, and gave a comment there
    let anyone = journey.link_for_anyone(&copy).await;
    let priya = journey.joined_as_guest(&anyone, "Priya").await;
    let hers = journey
        .drafted_as_guest(&priya, &copy, "Priya's own words.")
        .await;
    journey.submitted_as_guest(&priya, &[&hers]).await;
    // and: lena, who joined it through the link mailed to her address, and gave a comment there
    crate::journeys::invited_into(&journey, &copy, "lena@example.com").await;
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let shared = crate::journeys::link_mailed_to(drop, "lena@example.com", "/shared#")
        .await
        .expect("the share should have been mailed with its link");
    let forget = crate::journeys::forget_token_mailed_to(drop, "lena@example.com")
        .await
        .expect("the share should have been mailed with a link to forget");
    let lena = journey.joined_as_guest(&shared, "Lena").await;
    let hers = journey
        .drafted_as_guest(&lena, &copy, "Lena's own words.")
        .await;
    journey.submitted_as_guest(&lena, &[&hers]).await;
    let words = "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%own words%'";
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM feedback")
                .await
                == 2
                && journey
                    .backend
                    .count("guests", "SELECT count(*) FROM guests")
                    .await
                    == 2
        })
        .await,
        "the feedback lists both comments, and the guests both guests"
    );

    // when: priya asks from her menu to be forgotten with her comments
    server
        .delete("/api/guests/current?delete_comments=true")
        .clear_cookies()
        .add_header(COOKIE, priya.as_str())
        .await
        .assert_status(StatusCode::NO_CONTENT);
    // and: lena asks the same through the link in her mail, signed out
    server
        .post("/api/guests/forget")
        .clear_cookies()
        .json(&json!({ "token": forget, "delete_comments": true }))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: no word either of them gave is kept
    assert!(
        until(|| async { journey.backend.count("feedback", words).await == 0 }).await,
        "the feedback hears they were forgotten and erases what they wrote from its history"
    );
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "feedback",
                    "SELECT count(*) FROM feedback WHERE comment LIKE '%own words%'",
                )
                .await
                == 0
        })
        .await,
        "the list of feedback catches up with the pieces erased"
    );
    // and: each comment keeps its place
    assert_eq!(
        journey
            .backend
            .count("feedback", "SELECT count(*) FROM feedback")
            .await,
        2,
        "each piece stays where it was given, so the replies of others on it still read"
    );
    let given: Value = server
        .get(&format!("/api/feedback/on?subjects=reading_copy:{copy}"))
        .await
        .json();
    assert!(
        !given.to_string().contains("own words"),
        "ada finds both pieces, saying nothing: {given}"
    );
    // and: neither is a guest any more, nor named anywhere
    for (feature, counting) in [
        ("guests", "SELECT count(*) FROM guests"),
        ("guests", "SELECT count(*) FROM guest_sessions"),
        ("feedback", "SELECT count(*) FROM guest_names"),
        (
            "notifications",
            "SELECT count(*) FROM notices WHERE guest IS NOT NULL",
        ),
    ] {
        assert!(
            until(|| async { journey.backend.count(feature, counting).await == 0 }).await,
            "{feature} forgets them: {counting}"
        );
    }
    assert_eq!(
        journey
            .backend
            .count(
                "guests",
                "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%\"Priya\"%' OR CAST(body AS TEXT) LIKE '%\"Lena\"%'"
            )
            .await,
        0,
        "a guest forgotten leaves no name in the history of the guests"
    );
    // and: priya's session lets her in no more
    journey
        .signed_in_guest(&priya)
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    // and: nothing was given up on the way
    let stuck = journey
        .backend
        .read(
            "messaging",
            "SELECT listener || ': ' || why FROM dead_letters",
        )
        .await;
    assert!(
        stuck.is_empty(),
        "a sweep that dead-letters has half finished: {stuck:?}"
    );
    journey.end().await;
}
