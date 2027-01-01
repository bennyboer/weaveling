use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use clock::TickingClock;
use feedback_contract::{
    AboutDTO, DraftFeedbackRequest, FeedbackDTO, SubmitDraftsRequest, VisibilityDTO, refused,
};
use limits::Limit;
use serde_json::Value;
use time::Duration;

use crate::support;
use crate::support::{NOW, READING_COPY};
use crate::wiring;

/// The feedback on a clock that moves an hour on each time it is asked to, so the hourly hold on giving never bites.
struct Busy {
    clock: Arc<TickingClock>,
    hours: i64,
}

impl Busy {
    fn new() -> Self {
        Self {
            clock: Arc::new(TickingClock::at(clock::at(NOW))),
            hours: 0,
        }
    }

    fn an_hour_later(&mut self) {
        self.hours += 1;
        self.clock.set(clock::at(NOW) + Duration::hours(self.hours));
    }
}

async fn drafting(server: &TestServer, about: AboutDTO, saying: &str) -> TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about,
            visibility: VisibilityDTO::Members,
            comment: support::saying(saying),
        })
        .await
}

fn a_reply_to(root: &str) -> AboutDTO {
    AboutDTO::Feedback {
        feedback: root.to_owned(),
    }
}

fn refused_as_full(response: TestResponse, limit: Limit) {
    response.assert_status(StatusCode::CONFLICT);
    let problem = response.json::<Value>();
    assert_eq!(problem["type"], refused::LIMIT_REACHED);
    assert_eq!(problem["most"], limit.most());
}

#[tokio::test]
async fn whoever_keeps_as_many_drafts_on_a_copy_as_one_may_is_told_there_is_no_room_for_another() {
    // given: bea, keeping as many drafts on the copy as one may keep
    let mut busy = Busy::new();
    let feedback = wiring::a_workbench_on(busy.clock.clone()).await;
    let bea = support::unsettled_as(&feedback, "account_bea");
    let most = feedback_core::DRAFTS_PER_READING_COPY.most();
    for each in 0..most {
        if each % 250 == 0 {
            busy.an_hour_later();
        }
        drafting(&bea, support::a_passage(), "Again.")
            .await
            .assert_status(StatusCode::CREATED);
    }
    feedback.settle().await;

    // when: she drafts one more
    let refused = drafting(&bea, support::a_passage(), "One too many").await;

    // then: she is told there is no room for it
    refused_as_full(refused, feedback_core::DRAFTS_PER_READING_COPY);
    // and: otto still drafts there
    support::drafted(
        &support::as_(&feedback, "account_otto"),
        support::a_passage(),
        support::saying("Mine."),
    )
    .await;
}

#[tokio::test]
async fn a_comment_with_as_many_replies_as_it_may_have_is_told_there_is_no_room_for_another() {
    // given: a comment of ada's with as many replies as one may have, from the authors
    let mut busy = Busy::new();
    let feedback = wiring::a_workbench_on(busy.clock.clone()).await;
    let ada = support::as_(&feedback, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let root = support::submitting_on(&ada, READING_COPY)
        .await
        .json::<Vec<FeedbackDTO>>()
        .remove(0)
        .id;
    let otto = support::unsettled_as(&feedback, "account_otto");
    let most = feedback_core::REPLIES_PER_COMMENT.most();
    for each in 0..most {
        if each % 250 == 0 {
            busy.an_hour_later();
        }
        drafting(&otto, a_reply_to(&root), "These.")
            .await
            .assert_status(StatusCode::CREATED);
    }
    feedback.settle().await;

    // when: hedy replies once more
    let refused = drafting(
        &support::as_(&feedback, "account_hedy"),
        a_reply_to(&root),
        "One too many",
    )
    .await;

    // then: she is told there is no room for it
    refused_as_full(refused, feedback_core::REPLIES_PER_COMMENT);
}

#[tokio::test]
async fn a_copy_with_as_many_comments_as_it_may_have_is_told_there_is_no_room_for_another() {
    // given: as many comments on the copy as it may have, submitted by its members a hundred at a time
    let mut busy = Busy::new();
    let feedback = wiring::a_workbench_on(busy.clock.clone()).await;
    let givers = ["account_ada", "account_bea", "account_otto", "account_hedy"];
    let most = feedback_core::COMMENTS_PER_READING_COPY.most();
    for batch in 0..most / 100 {
        busy.an_hour_later();
        let giver = support::unsettled_as(&feedback, givers[batch % givers.len()]);
        let mut drafts = Vec::new();
        for _ in 0..100 {
            let response = drafting(&giver, support::a_passage(), "Again.").await;
            response.assert_status(StatusCode::CREATED);
            drafts.push(response.json::<FeedbackDTO>().id);
        }
        giver
            .post("/feedback/submitted")
            .json(&SubmitDraftsRequest { drafts })
            .await
            .assert_status_ok();
        feedback.settle().await;
    }

    // when: ada drafts one more
    let refused = drafting(
        &support::as_(&feedback, "account_ada"),
        support::a_passage(),
        "One too many",
    )
    .await;

    // then: she is told there is no room for it
    refused_as_full(refused, feedback_core::COMMENTS_PER_READING_COPY);
}
