use std::time::Instant;

use axum::Router;
use axum::extract::{MatchedPath, Request};
use axum::http::Method;
use axum::http::header::CONTENT_TYPE;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};

const PROMETHEUS_TEXT: &str = "text/plain; version=0.0.4; charset=utf-8";

pub const HTTP_REQUESTS: &str = "weaveling_http_requests_total";
pub const HTTP_ANSWER_SECONDS: &str = "weaveling_http_answer_seconds";
/// Always 1, labelled with the build of the client the instance hands out, so two builds running at once can be seen.
pub const BUILD_INFO: &str = "weaveling_build_info";

/// What the build is called where the instance hands out no client, or cannot read which build it is.
const UNKNOWN_BUILD: &str = "unknown";

/// The bounds, in seconds, that every timing is sorted into.
/// Two seconds is one of them, so the alert on slow answers can read it straight off.
const SECONDS_BOUNDS: [f64; 12] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0,
];

/// Starts counting for the whole process and gives back what renders the counts.
/// A process holds one recorder only, so this is called once, as the instance starts.
pub fn counting() -> PrometheusHandle {
    crate::measuring::measured()
        .install_recorder()
        .expect("no other recorder should be installed")
}

fn measured() -> PrometheusBuilder {
    PrometheusBuilder::new()
        .set_buckets_for_metric(Matcher::Suffix("_seconds".to_owned()), &SECONDS_BOUNDS)
        .expect("the bounds are written here and are not empty")
}

/// Tells which build of the client the instance hands out, as a measure that is always 1.
pub fn telling_the_build(build: Option<&str>) {
    metrics::gauge!(BUILD_INFO, "build" => build.unwrap_or(UNKNOWN_BUILD).to_owned()).set(1.0);
}

/// The one route Prometheus asks: `/metrics`, the counts in Prometheus's text format.
/// Each time it is asked, the counts are first brought up to date.
pub fn serving_the_metrics(counted: PrometheusHandle) -> Router {
    Router::new().route(
        "/metrics",
        get(move || {
            let counted = counted.clone();
            async move {
                counted.run_upkeep();
                ([(CONTENT_TYPE, PROMETHEUS_TEXT)], counted.render())
            }
        }),
    )
}

/// Counts each request by its route, method and status, and times how long the answer took.
/// The route is the pattern it matched, so the counts stay few however many projects there are.
/// A request that matched no route counts as `unmatched`.
pub fn timing_the_answers(routes: Router) -> Router {
    routes.layer(middleware::from_fn(timed))
}

async fn timed(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |path| path.as_str().to_owned());
    let method = crate::measuring::method_of(request.method());
    let started = Instant::now();
    let answer = next.run(request).await;
    metrics::histogram!(HTTP_ANSWER_SECONDS, "method" => method, "route" => route.clone())
        .record(started.elapsed());
    metrics::counter!(
        HTTP_REQUESTS,
        "method" => method,
        "route" => route,
        "status" => answer.status().as_u16().to_string()
    )
    .increment(1);

    answer
}

fn method_of(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::HEAD => "HEAD",
        Method::OPTIONS => "OPTIONS",
        _ => "OTHER",
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::post;
    use tower::ServiceExt;

    use super::*;

    fn some_routes() -> Router {
        let api = Router::new()
            .route("/projects/{project}", get(|| async { "a project" }))
            .route(
                "/projects",
                post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "jammed") }),
            );

        crate::measuring::timing_the_answers(Router::new().nest("/api", api))
    }

    async fn asked(method: &str, path: &str) {
        some_routes()
            .oneshot(
                axum::http::Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .expect("should build the request"),
            )
            .await
            .expect("the routes always answer");
    }

    #[tokio::test]
    async fn requests_are_counted_by_the_route_they_matched_and_how_they_were_answered() {
        // given: a recorder that counts as an instance does
        let recorder = crate::measuring::measured().build_recorder();
        let counted = recorder.handle();
        let _counting = metrics::set_default_local_recorder(&recorder);

        // when: two projects are asked for, one is made and fails, and a path matches nothing
        asked("GET", "/api/projects/loom").await;
        asked("GET", "/api/projects/weft").await;
        asked("POST", "/api/projects").await;
        asked("GET", "/api/nothing/here").await;
        asked("BREW", "/api/projects/loom").await;

        // then: each is counted under its route pattern, not its path, with its status
        let rendered = counted.render();
        for line in [
            "weaveling_http_requests_total{method=\"GET\",route=\"/api/projects/{project}\",status=\"200\"} 2",
            "weaveling_http_requests_total{method=\"POST\",route=\"/api/projects\",status=\"500\"} 1",
            "weaveling_http_requests_total{method=\"GET\",route=\"unmatched\",status=\"404\"} 1",
            "weaveling_http_requests_total{method=\"OTHER\",route=\"/api/projects/{project}\",status=\"405\"} 1",
            "weaveling_http_answer_seconds_count{method=\"GET\",route=\"/api/projects/{project}\"} 2",
        ] {
            assert!(rendered.contains(line), "{line} is missing from {rendered}");
        }
    }

    #[test]
    fn the_build_handed_out_is_told_as_a_measure_of_one() {
        // given: a recorder that counts as an instance does
        let recorder = crate::measuring::measured().build_recorder();
        let counted = recorder.handle();

        // when: one instance tells its build, and another knows none
        metrics::with_local_recorder(&recorder, || {
            crate::measuring::telling_the_build(Some("0a1b2c3d"));
            crate::measuring::telling_the_build(None);
        });

        // then: each build is told with a value of one
        let rendered = counted.render();
        for line in [
            "weaveling_build_info{build=\"0a1b2c3d\"} 1",
            "weaveling_build_info{build=\"unknown\"} 1",
        ] {
            assert!(rendered.contains(line), "{line} is missing from {rendered}");
        }
    }

    #[tokio::test]
    async fn timings_are_sorted_into_bounds_that_include_two_seconds() {
        // given: a recorder that counts as an instance does
        let recorder = crate::measuring::measured().build_recorder();
        let counted = recorder.handle();
        let _counting = metrics::set_default_local_recorder(&recorder);

        // when: a project is asked for
        asked("GET", "/api/projects/loom").await;

        // then: its timing is sorted into buckets, one of them ending at two seconds
        let rendered = counted.render();
        let bucket = "weaveling_http_answer_seconds_bucket{method=\"GET\",route=\"/api/projects/{project}\",le=\"2\"} 1";
        assert!(
            rendered.contains(bucket),
            "{bucket} is missing from {rendered}"
        );
    }
}
