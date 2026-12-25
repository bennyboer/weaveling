use std::time::Duration;

use serde_json::{Value, json};

use super::*;

fn asked(method: &str, address: &str, body: Option<Value>) -> Asked {
    Asked {
        method: method.to_owned(),
        address: address.to_owned(),
        headers: body
            .is_some()
            .then(|| ("Content-Type".to_owned(), "application/json".to_owned()))
            .into_iter()
            .collect(),
        body: body
            .map(|told| told.to_string().into_bytes())
            .unwrap_or_default(),
    }
}

async fn listed_once_heard(app: &InThePage, name: &str) -> bool {
    for _ in 0..200 {
        let listed = app.answer(asked("GET", "/api/projects", None)).await;
        if told(&listed).to_string().contains(name) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    false
}

fn told(answered: &Answered) -> Value {
    serde_json::from_slice(&answered.body).expect("the answer is JSON")
}

#[tokio::test]
async fn the_app_in_the_page_runs_without_accounts() {
    // given: the app started in the page
    let app = InThePage::started().await;

    // when: the client asks how the service runs
    let answered = app.answer(asked("GET", "/api/service/mode", None)).await;

    // then: it tells there are no accounts
    assert_eq!(answered.status, 200);
    assert_eq!(told(&answered)["accounts"], Value::Null);
}

#[tokio::test]
async fn what_is_sent_with_a_body_is_listed_once_its_message_is_heard() {
    // given: the app started in the page
    let app = InThePage::started().await;

    // when: a project is created with its name in the body
    let created = app
        .answer(asked(
            "POST",
            "/api/projects",
            Some(json!({ "name": "The loom" })),
        ))
        .await;

    // then: it is created
    assert_eq!(created.status, 201);
    // and: the list, kept by listening, shows it once the relays handed its message on
    assert!(listed_once_heard(&app, "The loom").await);
}

#[tokio::test]
async fn headers_are_handed_back_as_they_were_answered() {
    // given: the app started in the page
    let app = InThePage::started().await;

    // when: the client asks how the service runs
    let answered = app.answer(asked("GET", "/api/service/mode", None)).await;

    // then: the content type comes back with the answer
    assert!(
        answered
            .headers
            .iter()
            .any(|(name, value)| name == "content-type" && value.starts_with("application/json"))
    );
}

#[tokio::test]
async fn a_request_that_cannot_be_put_together_is_refused_as_bad() {
    // given: the app started in the page
    let app = InThePage::started().await;

    // when: the client asks with a method no request can have
    let answered = app
        .answer(asked("NOT A METHOD", "/api/projects", None))
        .await;

    // then: it is refused as a bad request
    assert_eq!(answered.status, 400);
}

#[tokio::test]
async fn the_events_of_a_project_made_in_the_page_are_back_in_an_app_started_from_its_snapshot() {
    // given: the app started in the page, joining its snapshots, and a project made in it
    let snapshots = Snapshots::new();
    let app = InThePage::started_from(&snapshots, None).await;
    let created = app
        .answer(asked(
            "POST",
            "/api/projects",
            Some(json!({ "name": "The loom" })),
        ))
        .await;
    assert_eq!(created.status, 201);

    // when: a snapshot is taken and an app is started anew from it
    let snapshot = snapshots.taken().await;
    let started_anew = Snapshots::new();
    let _anew = InThePage::started_from(&started_anew, Some(snapshot.clone())).await;

    // then: the snapshot holds the project's events
    assert!(
        snapshot.parts["projects/events"]
            .to_string()
            .contains("The loom")
    );
    // and: its outbox and the deliveries are kept beside them
    assert!(snapshot.parts.contains_key("projects/outbox"));
    assert!(snapshot.parts.contains_key("messaging/deliveries"));
    // and: the app started anew holds them again
    assert_eq!(
        started_anew.taken().await.parts["projects/events"],
        snapshot.parts["projects/events"]
    );
}
