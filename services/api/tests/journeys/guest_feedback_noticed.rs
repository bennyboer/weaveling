use std::fs;
use std::path::Path;
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::Value;

use super::{Backend, Journey, until};

/// Whether a mail to the address was dropped whose subject or body holds the words.
fn mailed_to_saying(drop: &Path, address: &str, saying: &str) -> bool {
    fs::read_dir(drop)
        .expect("the drop should have been made")
        .map(|entry| {
            serde_json::from_slice::<Value>(
                &fs::read(entry.expect("an entry").path()).expect("readable"),
            )
            .expect("a mail as JSON")
        })
        .filter(|mail| mail["to"] == address)
        .any(|mail| {
            [&mail["subject"], &mail["body"]]
                .iter()
                .filter_map(|told| told.as_str())
                .any(|told| told.contains(saying))
        })
}

pub async fn feedback_a_guest_gives_is_told_a_member_watching_by_the_bell_and_by_mail_naming_the_guest<
    B: Backend,
>() {
    // given: ada watching a reading copy of her project
    let journey = Journey::<B>::signed_in("guest-feedback-noticed").await;
    let server = &journey.server;
    let project = journey.project("Watched").await;
    let copy = journey.reading_copy(&project).await;
    let watching = format!("/api/feedback/watching?subject=reading_copy:{copy}");
    assert!(
        until(|| async { server.put(&watching).await.status_code() == StatusCode::NO_CONTENT })
            .await,
        "she may watch a copy of her own project once the feedback heard of it"
    );
    // and: the feedback lists her among its watchers
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM watches")
                .await
                == 1
        })
        .await,
        "a submission tells only the watchers listed when it is made"
    );
    // and: priya, who joined it as a guest
    let token = journey.link_for_anyone(&copy).await;
    let priya = journey.joined_as_guest(&token, "Priya").await;
    // and: the feedback heard her name, which a submission carries along
    let named = "SELECT count(*) FROM guest_names WHERE name = 'Priya'";
    assert!(
        until(|| async { journey.backend.count("feedback", named).await == 1 }).await,
        "a guest the feedback has not heard of yet gives feedback without a name"
    );

    // when: priya gives a comment there
    let hers = journey
        .drafted_as_guest(&priya, &copy, "A lovely start.")
        .await;
    journey.submitted_as_guest(&priya, &[&hers]).await;

    // then: ada is told in the bell, priya named as a guest
    let mut noticed = Value::Null;
    for _ in 0..1_000 {
        let notices: Value = server
            .get("/api/notifications?channel=bell")
            .await
            .json::<Value>()["notices"]
            .clone();
        if let Some(found) = notices.as_array().and_then(|all| {
            all.iter().find(|notice| {
                notice["about"]["kind"] == "feedback-given"
                    && notice["about"]["by_a_guest"]["name"].is_string()
            })
        }) {
            noticed = found.clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        noticed["about"]["by_a_guest"]["name"], "Priya",
        "notifications hears of the submission and notes it for whoever watches the copy"
    );
    assert_eq!(noticed["about"]["subject"]["id"], copy.as_str());
    assert_eq!(noticed["about"]["comments"], 1);
    // and: by mail, priya named
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    assert!(
        until(|| async { mailed_to_saying(drop, "ada@example.com", "Priya") }).await,
        "feedback on what she watches comes by mail as well as by the bell, from the start"
    );
    journey.end().await;
}
