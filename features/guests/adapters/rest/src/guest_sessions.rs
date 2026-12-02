use axum::extract::{Request, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use guests_contract::{GUEST_SESSION_COOKIE, SignedInGuestDTO};
use guests_core::{GuestSession, GuestSessionToken, GuestsCore, GuestsError, SignedInGuest};
use serving::Problem;

use crate::problem_of;

/// Lets requests through to other features' routes for a guest signed in, acting as that guest.
#[derive(Clone)]
pub struct AdmittingGuests(GuestsCore);

impl AdmittingGuests {
    pub fn new(guests: GuestsCore) -> Self {
        Self(guests)
    }

    /// Lets the request through with the cookie of a guest's session that still runs, acting as that guest;
    /// refuses it otherwise as holding no session.
    pub async fn admitted(&self, request: Request, next: Next) -> Response {
        admitting_only_guests(State(self.0.clone()), request, next).await
    }
}

/// Lets a request through only with the cookie of a guest's session that still runs, acting as that guest.
pub(crate) async fn admitting_only_guests(
    State(guests): State<GuestsCore>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(token) = session_token_in_cookie(request.headers()) else {
        return problem_of(GuestsError::NoSession).into_response();
    };

    match guests.signed_in_guest(&token).await {
        Ok(here) => {
            request.extensions_mut().insert(here.guest.acting());
            request.extensions_mut().insert(here);
            next.run(request).await
        }
        Err(refusal) => problem_of(refusal).into_response(),
    }
}

pub(crate) async fn signed_in_guest(
    State(guests): State<GuestsCore>,
    Extension(guest): Extension<SignedInGuest>,
) -> Result<Json<SignedInGuestDTO>, Problem> {
    Ok(Json(SignedInGuestDTO {
        name: guest.joined.name.as_str().to_owned(),
        subject: crate::subject_dto(&guest.joined.subject),
        subject_name: guests
            .subject_name(&guest.joined.subject)
            .await
            .map_err(problem_of)?,
        left_email: guest.joined.email.is_some(),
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
