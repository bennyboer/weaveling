use eventsourcing::{AccountId, Agent};
use feedback_contract::FeedbackDTO;
use guests_support::{HearsGuestAccess, Subject};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;
use crate::wiring::Fed;

/// The feedback, having heard that marta, an account outside the loom project, joined its copy as herself.
async fn marta_joined() -> Fed {
    let feedback = wiring::a_workbench().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Account(AccountId::from("account_marta")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of an account that joined should succeed");

    feedback
}

/// Marta's comments given on the copy, so many of them, answered by their ids.
async fn given_by_marta(feedback: &Fed, how_many: usize) -> Vec<String> {
    let marta = support::as_(feedback, "account_marta");
    for said in 0..how_many {
        support::drafted(
            &marta,
            support::a_passage(),
            support::saying(&said.to_string()),
        )
        .await;
    }
    let given = support::submitting_on(&marta, READING_COPY).await;
    given.assert_status_ok();

    given
        .json::<Vec<FeedbackDTO>>()
        .into_iter()
        .map(|piece| piece.id)
        .collect()
}

/// How often roles were asked for while ada asked once.
async fn roles_asked_by_ada(feedback: &Fed, asked: &str) -> usize {
    let ada = support::as_(feedback, "account_ada");
    feedback.settle().await;
    let before = feedback.roles_asked();
    ada.get(asked).await.assert_status_ok();

    feedback.roles_asked() - before
}

#[tokio::test]
async fn listing_the_feedback_of_a_guest_asks_once_whether_they_may_read_however_much_they_gave() {
    // given: two comments marta gave as a guest
    let feedback = marta_joined().await;
    given_by_marta(&feedback, 2).await;
    let on_the_copy = format!("/feedback/on?subjects=reading_copy:{READING_COPY}");
    let for_two = roles_asked_by_ada(&feedback, &on_the_copy).await;

    // when: she gives four more, and ada lists the copy's feedback again
    given_by_marta(&feedback, 4).await;
    let for_six = roles_asked_by_ada(&feedback, &on_the_copy).await;

    // then: roles are asked as often for six of them as for two
    assert_eq!(for_six, for_two);
}

#[tokio::test]
async fn pieces_asked_by_their_ids_ask_once_for_each_project_however_many_there_are() {
    // given: two comments marta gave as a guest, and four more
    let feedback = marta_joined().await;
    let two = given_by_marta(&feedback, 2).await;
    let six: Vec<String> = two
        .iter()
        .cloned()
        .chain(given_by_marta(&feedback, 4).await)
        .collect();

    // when: ada asks for the two, then for all six, by their ids
    let for_two = roles_asked_by_ada(
        &feedback,
        &format!("/feedback/pieces?ids={}", two.join(",")),
    )
    .await;
    let for_six = roles_asked_by_ada(
        &feedback,
        &format!("/feedback/pieces?ids={}", six.join(",")),
    )
    .await;

    // then: roles are asked as often for six of them as for two
    assert_eq!(for_six, for_two);
}
