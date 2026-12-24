use accounts_contract::SESSION_COOKIE;
use axum::Router;
use axum::extract::Request;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::middleware::{self, Next};
use axum::response::Response;
use guests_contract::GUEST_SESSION_COOKIE;

const HTTPS_ONLY_PREFIX: &str = "__Host-";
const HTTPS_ONLY_MARK: &str = "Secure";
const SESSION_COOKIES: [&str; 2] = [SESSION_COOKIE, GUEST_SESSION_COOKIE];

/// Lets browsers keep the session cookies over plain http, at an address on a home network, say.
/// Browsers keep a cookie named with `__Host-` or marked `Secure` only over https or at localhost.
/// So the session cookies go out without the prefix and the mark.
/// When they come back, they get the names the features know again.
pub fn signing_in_over_plain_http(routes: Router) -> Router {
    routes.layer(middleware::from_fn(over_plain_http))
}

async fn over_plain_http(mut request: Request, next: Next) -> Response {
    rewritten(request.headers_mut(), COOKIE, as_the_features_know);
    let mut response = next.run(request).await;
    rewritten(response.headers_mut(), SET_COOKIE, fit_for_plain_http);

    response
}

fn rewritten(headers: &mut HeaderMap, name: HeaderName, rewrite: fn(&str) -> String) {
    let values: Vec<HeaderValue> = headers
        .get_all(&name)
        .iter()
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(|written| HeaderValue::from_str(&rewrite(written)).ok())
                .unwrap_or_else(|| value.clone())
        })
        .collect();
    headers.remove(&name);
    for value in values {
        headers.append(&name, value);
    }
}

fn as_the_features_know(cookies: &str) -> String {
    cookies
        .split(';')
        .map(str::trim)
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            match SESSION_COOKIES
                .iter()
                .find(|known| crate::plain_http::without_prefix(known) == name)
            {
                Some(known) => format!("{known}={value}"),
                None => pair.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn fit_for_plain_http(set_cookie: &str) -> String {
    if !SESSION_COOKIES
        .iter()
        .any(|known| set_cookie.starts_with(&format!("{known}=")))
    {
        return set_cookie.to_owned();
    }

    crate::plain_http::without_prefix(set_cookie)
        .split(';')
        .map(str::trim)
        .filter(|part| !part.eq_ignore_ascii_case(HTTPS_ONLY_MARK))
        .collect::<Vec<_>>()
        .join("; ")
}

fn without_prefix(name: &str) -> &str {
    name.strip_prefix(HTTPS_ONLY_PREFIX).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use axum::response::AppendHeaders;
    use axum::routing;
    use axum_test::TestServer;

    use super::*;

    fn a_server() -> TestServer {
        let routes = Router::new()
            .route(
                "/api/sessions",
                routing::post(|| async {
                    (
                        AppendHeaders([
                            (
                                SET_COOKIE,
                                format!(
                                    "{SESSION_COOKIE}=token; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=60"
                                ),
                            ),
                            (SET_COOKIE, "theme=dark; Secure; Path=/".to_owned()),
                        ]),
                        "signed in",
                    )
                }),
            )
            .route(
                "/api/cookies",
                routing::get(|headers: HeaderMap| async move {
                    headers
                        .get(COOKIE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .to_owned()
                }),
            );

        TestServer::new(signing_in_over_plain_http(routes))
    }

    #[tokio::test]
    async fn a_session_cookie_goes_out_fit_for_plain_http() {
        // given: an instance letting people sign in over plain http
        let server = a_server();

        // when: someone signs in
        let response = server.post("/api/sessions").await;

        // then: the session cookie goes out without the prefix and the mark asking for https
        let set: Vec<String> = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .map(|value| value.to_str().expect("text").to_owned())
            .collect();
        assert!(
            set.contains(
                &"weaveling_session=token; HttpOnly; SameSite=Strict; Path=/; Max-Age=60"
                    .to_owned()
            ),
            "{set:?}"
        );
        // and: any other cookie goes out as it was set
        assert!(
            set.contains(&"theme=dark; Secure; Path=/".to_owned()),
            "{set:?}"
        );
    }

    #[tokio::test]
    async fn a_session_cookie_comes_back_under_the_name_the_features_know() {
        // given: an instance letting people sign in over plain http
        let server = a_server();

        // when: a browser sends both session cookies as it kept them, beside another
        let heard = server
            .get("/api/cookies")
            .add_header(
                COOKIE,
                "theme=dark; weaveling_session=ada; weaveling_guest=grace",
            )
            .await
            .text();

        // then: the features hear the session cookies under their own names, the other as it was
        assert_eq!(
            heard,
            format!("theme=dark; {SESSION_COOKIE}=ada; {GUEST_SESSION_COOKIE}=grace")
        );
    }
}
