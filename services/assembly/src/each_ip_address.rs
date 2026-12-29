use std::net::IpAddr;
#[cfg(not(target_arch = "wasm32"))]
use std::net::SocketAddr;
use std::sync::Arc;

use admission::Recognised;
#[cfg(not(target_arch = "wasm32"))]
use axum::extract::ConnectInfo;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use clock::Clock;
use limits::{Admission, RateLimiter};
use serving::Problem;

/// What the throttles count the asks of one IP address under.
pub const ASKING_EACH_IP_ADDRESS: &str = "asking-each-ip-address";

/// Holds back an IP address that asks too much of the instance while nobody is recognised:
/// signing up, signing in, codes and guests' links. Only what may change something is counted,
/// as reading changes nothing. Past its rate limit, the IP address waits for its next stretch.
#[derive(Clone)]
pub struct HoldingBack {
    pub limiter: RateLimiter,
    pub clock: Arc<dyn Clock>,
}

pub async fn holding_back(
    State(holding): State<HoldingBack>,
    request: Request,
    next: Next,
) -> Response {
    let recognised = request.extensions().get::<Recognised>().is_some();
    let reading = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if recognised || reading {
        return next.run(request).await;
    }
    let Some(asked_from) = crate::each_ip_address::asked_from(&request) else {
        return next.run(request).await;
    };

    match holding
        .limiter
        .admit_about(&asked_from.to_string(), holding.clock.now())
        .await
    {
        Ok(Admission::Admitted) => next.run(request).await,
        Ok(Admission::Wait(wait)) => Problem::waiting(
            accounts_contract::refused::THROTTLED,
            "this IP address asked too often, try again later",
            wait,
        )
        .into_response(),
        Err(why) => {
            tracing::warn!(error = %why, "the asks of an IP address could not be counted");
            next.run(request).await
        }
    }
}

/// The IP address a request was asked from: the last one the proxy in front forwarded, or else
/// the address of whoever connected. A proxy such as Caddy sets the forwarded address itself,
/// so a caller cannot choose it. Served without a proxy, a caller could name any address.
/// Only the very last forwarded address is taken, as any before it are the caller's own words.
/// In the browser's demo nobody connects, so only a forwarded address counts there.
pub fn asked_from(request: &Request) -> Option<IpAddr> {
    let forwarded = request
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|last| last.trim().parse::<IpAddr>().ok());

    forwarded.or_else(|| crate::each_ip_address::connected_from(request))
}

#[cfg(not(target_arch = "wasm32"))]
fn connected_from(request: &Request) -> Option<IpAddr> {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(connected)| connected.ip())
}

#[cfg(target_arch = "wasm32")]
fn connected_from(_request: &Request) -> Option<IpAddr> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(forwarded: &[&str], connected: Option<&str>) -> Request {
        let mut request = Request::builder().uri("/api/accounts/sign-in");
        for each in forwarded {
            request = request.header("x-forwarded-for", *each);
        }
        let mut request = request
            .body(axum::body::Body::empty())
            .expect("the request is built");
        if let Some(connected) = connected {
            request.extensions_mut().insert(ConnectInfo(
                connected
                    .parse::<SocketAddr>()
                    .expect("the address is written well"),
            ));
        }
        request
    }

    #[test]
    fn the_last_address_forwarded_is_whom_the_proxy_saw() {
        // given: a request forwarded through two proxies, the caller naming an address of its own first
        let request = asked(
            &["10.0.0.1, 203.0.113.7", "198.51.100.2"],
            Some("172.18.0.5:41000"),
        );

        // when: where it was asked from is read
        let from = asked_from(&request);

        // then: it is the address the last proxy added
        assert_eq!(from, "198.51.100.2".parse().ok());
    }

    #[test]
    fn without_a_proxy_it_is_whoever_connected() {
        // given: a request nobody forwarded
        let request = asked(&[], Some("[2001:db8::1]:41000"));

        // expect: it was asked from whoever connected
        assert_eq!(asked_from(&request), "2001:db8::1".parse().ok());
    }

    #[test]
    fn an_address_unreadable_or_unknown_is_none() {
        // expect: nothing readable forwarded and nobody known to connect is no address
        assert_eq!(asked_from(&asked(&["somewhere"], None)), None);
        assert_eq!(asked_from(&asked(&[], None)), None);
    }
}
