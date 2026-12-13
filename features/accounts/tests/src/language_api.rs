use accounts_contract::{LanguageRequest, SignedInDTO, refused};
use axum::http::StatusCode;
use axum::http::header::COOKIE;
use axum_test::TestResponse;

use crate::totp_bench::{Served, refused_as, served};

impl Served {
    async fn speak(&self, cookie: &str, language: &str) -> TestResponse {
        self.server
            .put("/accounts/current/language")
            .add_header(COOKIE, cookie.to_owned())
            .json(&LanguageRequest {
                language: language.to_owned(),
            })
            .await
    }

    async fn language_spoken(&self, cookie: &str) -> Option<String> {
        let response = self.current(cookie).await;
        response.assert_status_ok();

        response.json::<SignedInDTO>().language
    }
}

#[tokio::test]
async fn a_language_chosen_is_told_with_the_session() {
    // given: Ada signed in, speaking no language yet
    let served = served(|wired| wired.accounts.clone()).await;
    let cookie = served.signed_in().await;
    assert_eq!(served.language_spoken(&cookie).await, None);

    // when: she chooses Brazilian Portuguese
    served
        .speak(&cookie, "pt-BR")
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: her session tells it
    assert_eq!(
        served.language_spoken(&cookie).await,
        Some("pt-BR".to_owned())
    );
}

#[tokio::test]
async fn a_language_weaveling_does_not_speak_is_refused() {
    // given: Ada signed in, speaking German
    let served = served(|wired| wired.accounts.clone()).await;
    let cookie = served.signed_in().await;
    served
        .speak(&cookie, "de")
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: she asks for Italian
    let response = served.speak(&cookie, "it").await;

    // then: it is refused
    refused_as(
        &response,
        StatusCode::BAD_REQUEST,
        refused::LANGUAGE_UNKNOWN,
    );
    // and: she still speaks German
    assert_eq!(served.language_spoken(&cookie).await, Some("de".to_owned()));
}

#[tokio::test]
async fn nobody_signed_in_chooses_a_language() {
    // given: nobody signed in
    let served = served(|wired| wired.accounts.clone()).await;

    // when: a language is chosen without a session
    let response = served
        .server
        .put("/accounts/current/language")
        .json(&LanguageRequest {
            language: "de".to_owned(),
        })
        .await;

    // then: it is refused
    response.assert_status(StatusCode::UNAUTHORIZED);
}
