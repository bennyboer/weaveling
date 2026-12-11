use admitting::{Recognised, Routes};
use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, StatusCode};
use axum::middleware;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use guests_contract::{GUEST_SESSION_COOKIE, SignedInGuestDTO};
use guests_core::{GuestSession, GuestSessionToken, GuestsCore, GuestsError, SignedInGuest};
use serving::Problem;

use crate::problem_of;

/// Recognises a guest signed in, for the service to know who calls.
#[derive(Clone)]
pub struct RecognisingGuests(GuestsCore);

impl RecognisingGuests {
    pub fn new(guests: GuestsCore) -> Self {
        Self(guests)
    }

    /// Recognises a guest by the cookie of their session that still runs, acting as them, and answers whether it did.
    pub async fn recognised(&self, request: &mut Request) -> Result<bool, Problem> {
        recognised(&self.0, request).await
    }
}

/// The routes, each call recognised as a guest where it holds their session, as the service recognises callers;
/// for the guests' own tests.
pub fn recognising(guests: GuestsCore, routes: Routes) -> Router {
    routes
        .served()
        .layer(middleware::from_fn_with_state(guests, recognise))
}

async fn recognise(State(guests): State<GuestsCore>, mut request: Request, next: Next) -> Response {
    match recognised(&guests, &mut request).await {
        Ok(_) => next.run(request).await,
        Err(problem) => problem.into_response(),
    }
}

async fn recognised(guests: &GuestsCore, request: &mut Request) -> Result<bool, Problem> {
    let Some(token) = session_token_in_cookie(request.headers()) else {
        return Ok(false);
    };

    match guests.signed_in_guest(&token).await {
        Ok(here) => {
            admitting::recognise(request, Recognised::Guest, here.guest.acting());
            request.extensions_mut().insert(here);
            Ok(true)
        }
        Err(GuestsError::NoSession | GuestsError::ShutOut) => Ok(false),
        Err(refusal) => Err(problem_of(refusal)),
    }
}

pub(crate) async fn signed_in_guest(
    State(guests): State<GuestsCore>,
    Extension(guest): Extension<SignedInGuest>,
) -> Result<Json<SignedInGuestDTO>, Problem> {
    Ok(Json(SignedInGuestDTO {
        name: guest
            .joined
            .who
            .name()
            .map(|name| name.as_str().to_owned())
            .unwrap_or_default(),
        subject: crate::subject_dto(&guest.joined.subject),
        subject_name: guests
            .subject_name(&guest.joined.subject)
            .await
            .map_err(problem_of)?,
        left_email: guest.joined.who.email().is_some(),
        consents: guests
            .consents_of(&guest.joined.project, &guest.joined.who)
            .await
            .map_err(problem_of)?
            .into_iter()
            .map(|consent| crate::purpose_of(consent).to_owned())
            .collect(),
    }))
}

/// Ends the session the cookie holds, the guest's other sessions left as they are, and lets go of the cookie.
pub(crate) async fn end_session(
    State(guests): State<GuestsCore>,
    headers: HeaderMap,
) -> Result<([(HeaderName, String); 1], StatusCode), Problem> {
    if let Some(token) = session_token_in_cookie(&headers) {
        guests.end_session(&token).await.map_err(problem_of)?;
    }

    Ok(([(SET_COOKIE, letting_go())], StatusCode::NO_CONTENT))
}

/// The cookie that holds a guest's session, for as long as the session lasts.
pub(crate) fn holding(session: &GuestSessionToken) -> String {
    format!(
        "{GUEST_SESSION_COOKIE}={}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={}",
        session.as_str(),
        GuestSession::LASTS.whole_seconds()
    )
}

fn letting_go() -> String {
    format!("{GUEST_SESSION_COOKIE}=; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=0")
}

/// The token of the guest's session, as the browser sent its cookie.
fn session_token_in_cookie(headers: &HeaderMap) -> Option<GuestSessionToken> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|sent| sent.to_str().ok())
        .flat_map(|sent| sent.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == GUEST_SESSION_COOKIE)
        .map(|(_, token)| GuestSessionToken::sent_back(token))
}
