use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum_test::TestResponse;
use serde_json::{Value, json};

use super::{Backend, Journey};

impl<B: Backend> Journey<B> {
    /// The token of a link to the copy for anyone, made once the guests heard of the copy and of the role of whoever asks.
    pub async fn link_for_anyone(&self, copy: &str) -> String {
        let asked = json!({
            "subject": format!("reading_copy:{copy}"),
            "for": "anyone",
            "purpose": "Beta readers",
        });
        for _ in 0..1_000 {
            let response = self
                .server
                .post("/api/guests/invitations")
                .json(&asked)
                .await;
            if response.status_code() == StatusCode::CREATED {
                return response.json::<Value>()[0]["invitation"]["token"]
                    .as_str()
                    .expect("a link made has a token")
                    .to_owned();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!(
            "the guests should hear of the copy and of the role of whoever asks, and make the link"
        )
    }

    /// The session cookie of a guest who joined through the link by the name given, signed out.
    pub async fn joined_as_guest(&self, token: &str, named: &str) -> String {
        let mut joined = None;
        for _ in 0..1_000 {
            let response = self
                .server
                .post("/api/guests/join")
                .clear_cookies()
                .json(&json!({ "token": token, "name": named }))
                .await;
            if response.status_code() == StatusCode::CREATED {
                joined = Some(response);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        joined
            .expect("the guests list the link, which its mail may outrun, and let the guest join")
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|set| set.to_str().ok())
            .find(|set| set.starts_with("__Host-weaveling_guest="))
            .and_then(|set| set.split(';').next())
            .expect("joining begins a session held in a cookie")
            .to_owned()
    }

    /// A draft on the whole of the copy by the guest of that session, begun once the feedback has let the guest in.
    pub async fn drafted_as_guest(&self, session: &str, copy: &str, saying: &str) -> String {
        self.heard_by_the_feedback(copy).await;
        let draft = json!({
            "about": { "kind": "reading_copy", "reading_copy": copy, "place": { "kind": "whole" } },
            "comment": [{ "kind": "paragraph", "runs": [{ "kind": "text", "text": saying }] }],
        });
        for _ in 0..1_000 {
            let response = self
                .server
                .post("/api/feedback")
                .clear_cookies()
                .add_header(COOKIE, session)
                .json(&draft)
                .await;
            if response.status_code() == StatusCode::CREATED {
                return super::id_in(&response.json(), "id");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!("the feedback should hear the guest joined, and take their draft")
    }

    /// Submits the guest's drafts named together, as the client does.
    pub async fn submitted_as_guest(&self, session: &str, drafts: &[&str]) {
        self.server
            .post("/api/feedback/submitted")
            .clear_cookies()
            .add_header(COOKIE, session)
            .json(&json!({ "drafts": drafts }))
            .await
            .assert_status_ok();
    }

    /// The guest asking, by the session cookie given, as whom the instance knows them.
    pub async fn signed_in_guest(&self, session: &str) -> TestResponse {
        self.server
            .get("/api/guests/sessions/current")
            .clear_cookies()
            .add_header(COOKIE, session)
            .await
    }

    /// Begins a session for the account of that address and password, in place of the one held.
    pub async fn signed_in_again(&self, email: &str, password: &str) {
        self.server
            .post("/api/sessions")
            .json(&json!({ "email": email, "password": password }))
            .await
            .assert_status_ok();
    }
}
