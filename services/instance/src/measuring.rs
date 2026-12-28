use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::routing::get;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};

const PROMETHEUS_TEXT: &str = "text/plain; version=0.0.4; charset=utf-8";

/// Starts counting for the whole process and gives back what renders the counts.
/// A process holds one recorder only, so this is called once, as the instance starts.
pub fn counting() -> PrometheusHandle {
    PrometheusBuilder::new()
        .install_recorder()
        .expect("no other recorder should be installed")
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
