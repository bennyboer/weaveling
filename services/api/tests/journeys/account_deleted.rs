use axum::http::StatusCode;
use serde_json::{Value, json};

use super::{Backend, Journey, PAST_THE_TRASH, until};

const SWEEPING_ACCOUNTS: &str = "sweep-deleted-accounts";

const ADA: (&str, &str) = ("ada@example.com", "correct horse battery");

const GRACE: (&str, &str) = ("grace@example.com", "another long password");

impl<B: Backend> Journey<B> {
    /// The account signed in asks for its deletion long enough ago that its thirty days are over,
    /// and the accounts sweep it away.
    async fn deleted_for_good(&self, password: &str) {
        *self.clock.ahead.lock().expect("nothing panics holding it") = -PAST_THE_TRASH;
        let asked = self
            .server
            .post("/api/accounts/current/deletion")
            .json(&json!({ "password": password }))
            .await;
        *self.clock.ahead.lock().expect("nothing panics holding it") = time::Duration::ZERO;
        asked.assert_status_ok();
        self.carry_out(SWEEPING_ACCOUNTS).await;
    }
}

pub async fn a_deleted_account_leaves_what_it_gave_naming_nobody_and_nothing_else_of_its_own<
    B: Backend,
>() {
    // given: grace, an author of ada's project
    let journey = Journey::<B>::signed_in("account-deleted").await;
    let server = &journey.server;
    let project = journey.project("Shared").await;
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": [GRACE.0],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;
    journey.signed_in_as_another(GRACE.0).await;
    crate::journeys::accepted_in_the_application(server, "Shared").await;
    // and: a reading copy she made, watched, with feedback she gave in it and a draft
    let copy = journey.reading_copy(&project).await;
    let lovely = journey.drafted_in(&copy, "Lovely.").await;
    journey.submitted(&[&lovely]).await;
    journey.drafted_in(&copy, "Still thinking.").await;
    let watching = format!("/api/feedback/watching?subject=reading_copy:{copy}");
    assert!(
        until(|| async { server.put(&watching).await.status_code() == StatusCode::NO_CONTENT })
            .await,
        "she may watch the copy she made"
    );
    let watched = crate::journeys::a_query_of(format!(
        "SELECT count(*) FROM watches WHERE subject_kind = 'reading_copy' AND subject_id = '{copy}'"
    ));
    assert!(
        until(|| async { journey.backend.count("feedback", watched).await == 1 }).await,
        "the feedback lists her among the copy's watchers"
    );
    // and: a notice told her of ada's feedback in it
    journey.signed_in_again(ADA.0, ADA.1).await;
    let given = journey.drafted_in(&copy, "Ada's word.").await;
    journey.submitted(&[&given]).await;
    let members: Value = server
        .get(&format!("/api/members?project={project}"))
        .await
        .json();
    let grace = members
        .as_array()
        .and_then(|all| all.iter().find(|member| member["role"] == "author"))
        .and_then(|member| member["account"].as_str())
        .expect("she is listed among the members")
        .to_owned();
    let her_notices = crate::journeys::a_query_of(format!(
        "SELECT count(*) FROM notices WHERE account = '{grace}'"
    ));
    assert!(
        until(|| async { journey.backend.count("notifications", her_notices).await > 0 }).await,
        "notifications hears of the feedback on the copy she watches and notes it for her"
    );
    // and: a copy of another project of ada's she joined as herself
    let elsewhere = journey.project("Elsewhere").await;
    let shared = journey.reading_copy(&elsewhere).await;
    let token = journey.link_for_anyone(&shared).await;
    journey.signed_in_again(GRACE.0, GRACE.1).await;
    crate::journeys::joined_as_herself(server, &token).await;
    let her_guest = crate::journeys::a_query_of(format!(
        "SELECT count(*) FROM guests WHERE account = '{grace}'"
    ));
    assert!(
        until(|| async { journey.backend.count("guests", her_guest).await == 1 }).await,
        "the list of guests hears she joined as herself"
    );

    // when: her account is deleted for good
    journey.deleted_for_good(GRACE.1).await;

    // then: no feature keeps her name any more
    for feature in ["readings", "feedback", "guests"] {
        assert!(
            until(|| async {
                journey
                    .backend
                    .count(feature, "SELECT count(*) FROM account_names")
                    .await
                    == 1
            })
            .await,
            "{feature} hears she was deleted and forgets her name, ada's alone kept"
        );
    }
    // and: the copy she made names no maker
    journey.signed_in_again(ADA.0, ADA.1).await;
    let copies: Value = server
        .get(&format!("/api/readings/copies?project={project}"))
        .await
        .json();
    assert_eq!(
        copies[0]["maker"],
        Value::Null,
        "the copy stays with the project, naming nobody"
    );
    // and: her draft is gone, no word of it kept
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "feedback",
                    "SELECT count(*) FROM feedback WHERE submitted_at IS NULL",
                )
                .await
                == 0
                && journey
                    .backend
                    .count(
                        "feedback",
                        "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%thinking%'",
                    )
                    .await
                    == 0
        })
        .await,
        "a deleted account's drafts are dropped, nobody may submit or find them any more"
    );
    // and: what she gave is kept, naming nobody
    assert_eq!(
        journey
            .backend
            .count(
                "feedback",
                "SELECT count(*) FROM feedback WHERE comment LIKE '%Lovely%'"
            )
            .await,
        1,
        "she did not ask for her comments to go, so they stay where she gave them"
    );
    let givers: Value = server
        .get(&format!("/api/feedback/givers?project={project}"))
        .await
        .json();
    let hers = givers
        .as_array()
        .and_then(|all| {
            all.iter()
                .find(|giver| giver["giver"] == format!("account:{grace}"))
        })
        .expect("she is still among the givers");
    assert_eq!(hers["name"], Value::Null);
    // and: she watches nothing
    let her_watches = crate::journeys::a_query_of(format!(
        "SELECT count(*) FROM watches WHERE account = '{grace}'"
    ));
    assert_eq!(journey.backend.count("feedback", her_watches).await, 0);
    // and: no notice of hers is kept
    assert!(
        until(|| async { journey.backend.count("notifications", her_notices).await == 0 }).await,
        "notifications hears she was deleted and forgets her notices"
    );
    // and: where she joined as herself, she is listed by no name
    let joined: Value = server
        .get(&format!("/api/guests?subject=reading_copy:{shared}"))
        .await
        .json();
    assert_eq!(
        (&joined[0]["with_account"], &joined[0]["name"]),
        (&json!(true), &Value::Null),
        "the guests keep that an account joined, never whose name it was"
    );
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
