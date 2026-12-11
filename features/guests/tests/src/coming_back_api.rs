use axum::http::StatusCode;
use guests_contract::{CameBackDTO, ComeBackRequest, JoinAsGuestRequest, JoinedDTO, SubjectDTO};

use crate::support::{IssuingAnswer, an_invitation, guest_session_set, guests, named};

#[tokio::test]
async fn a_guest_comes_back_through_their_own_link_as_themselves() {
    // given: priya, who joined the loom through a link and was told her own
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    let own = guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Priya".to_owned(),
            email: None,
            password: None,
            consents: Vec::new(),
        })
        .await
        .json::<JoinedDTO>()
        .personal_link
        .expect("a guest is told their own link");
    guests.settle().await;

    // when: she follows her own link, on another device
    let came_back = guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest { token: own.clone() })
        .await;

    // then: she is welcomed back by name, to what she reads, a session begun on that device
    came_back.assert_status_ok();
    let session = guest_session_set(&came_back).expect("coming back begins a session");
    assert!(!session.contains(&own));
    assert_eq!(
        came_back.json::<CameBackDTO>(),
        CameBackDTO {
            name: "Priya".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            feedback: None,
        }
    );
}

#[tokio::test]
async fn a_link_nobody_was_given_leads_nowhere() {
    // given: the guests, with nobody joined
    let guests = guests().await;

    // when: a link nobody was given is followed
    let came_back = guests
        .anyone()
        .post("/guests/sessions")
        .json(&ComeBackRequest {
            token: "nobody's".to_owned(),
        })
        .await;

    // then: it leads nowhere, and begins no session
    came_back.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(guest_session_set(&came_back), None);
}
