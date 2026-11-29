use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Json, Router};
use clock::Clock;
use guests_contract::{LinkDTO, LinksOnQuery, MakeLinkRequest, SubjectDTO};
use serving::Problem;

/// The links made so far, by the subject each leads to, kept in memory while nothing keeps them for good.
// TODO G2: the routes answer from `Link`, its store and its list, for owners and authors only.
#[derive(Clone)]
struct Stubbed {
    links: Arc<Mutex<Vec<(SubjectDTO, LinkDTO)>>>,
    clock: Arc<dyn Clock>,
}

pub fn router(clock: Arc<dyn Clock>) -> Router {
    Router::new()
        .route("/guests/links", routing::get(links_of).post(make))
        .route("/guests/links/{link}/withdrawn", routing::post(withdraw))
        .with_state(Stubbed {
            links: Arc::new(Mutex::new(Vec::new())),
            clock,
        })
}

/// A subject's links, the newest first, those withdrawn after all that still work.
async fn links_of(
    State(stubbed): State<Stubbed>,
    Query(asked): Query<LinksOnQuery>,
) -> Json<Vec<LinkDTO>> {
    let mut listed: Vec<LinkDTO> = stubbed
        .links
        .lock()
        .expect("the stubbed links are never poisoned")
        .iter()
        .filter(|(subject, _)| *subject == asked.subject)
        .map(|(_, link)| link.clone())
        .collect();
    listed.reverse();
    listed.sort_by_key(|link| link.withdrawn_at.is_some());

    Json(listed)
}

async fn make(
    State(stubbed): State<Stubbed>,
    Json(asked): Json<MakeLinkRequest>,
) -> (StatusCode, Json<LinkDTO>) {
    let mut links = stubbed
        .links
        .lock()
        .expect("the stubbed links are never poisoned");
    let made = LinkDTO {
        id: format!("link_{}", links.len() + 1),
        purpose: asked.purpose.trim().to_owned(),
        token: Some(format!("stubbed-token-{}", links.len() + 1)),
        joined: 0,
        at_most: asked.at_most,
        asks_password: asked.password.is_some(),
        made_at: clock::text::serialize(stubbed.clock.now()),
        withdrawn_at: None,
    };
    links.push((asked.subject, made.clone()));

    (StatusCode::CREATED, Json(made))
}

async fn withdraw(
    State(stubbed): State<Stubbed>,
    Path(link): Path<String>,
) -> Result<StatusCode, Problem> {
    let mut links = stubbed
        .links
        .lock()
        .expect("the stubbed links are never poisoned");
    let (_, found) = links
        .iter_mut()
        .find(|(_, known)| known.id == link)
        .ok_or_else(|| Problem::not_found(serving::NOT_FOUND, "there is no such link"))?;
    if found.withdrawn_at.is_none() {
        found.withdrawn_at = Some(clock::text::serialize(stubbed.clock.now()));
        found.token = None;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum_test::TestServer;
    use clock::FixedClock;
    use time::OffsetDateTime;

    use super::*;

    fn served() -> TestServer {
        TestServer::new(router(Arc::new(FixedClock::new(
            OffsetDateTime::UNIX_EPOCH,
        ))))
    }

    fn for_lena(copy: &str, purpose: &str) -> MakeLinkRequest {
        MakeLinkRequest {
            subject: SubjectDTO::ReadingCopy(copy.to_owned()),
            purpose: purpose.to_owned(),
            at_most: Some(1),
            password: None,
        }
    }

    #[tokio::test]
    async fn a_copy_s_links_are_listed_newest_first_and_withdrawn_ones_last_without_a_token() {
        // given: two links to a copy and one to another
        let server = served();
        for (copy, purpose) in [
            ("copy_1", "For Lena"),
            ("copy_1", "Writing group"),
            ("copy_2", "Elsewhere"),
        ] {
            server
                .post("/guests/links")
                .json(&for_lena(copy, purpose))
                .await
                .assert_status(StatusCode::CREATED);
        }

        // when: the first is withdrawn
        server
            .post("/guests/links/link_1/withdrawn")
            .await
            .assert_status(StatusCode::NO_CONTENT);

        // then: the copy's links are listed, the one still working first
        let listed = server
            .get("/guests/links?subject=reading_copy:copy_1")
            .await
            .json::<Vec<LinkDTO>>();
        assert_eq!(
            listed
                .iter()
                .map(|link| (link.purpose.as_str(), link.token.is_some()))
                .collect::<Vec<_>>(),
            [("Writing group", true), ("For Lena", false)]
        );
    }

    #[tokio::test]
    async fn withdrawing_a_link_that_is_not_there_is_not_found() {
        // expect: an unknown link is not found
        served()
            .post("/guests/links/link_9/withdrawn")
            .await
            .assert_status(StatusCode::NOT_FOUND);
    }
}
