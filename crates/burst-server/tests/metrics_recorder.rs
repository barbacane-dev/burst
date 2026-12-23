//! The Prometheus exporter receives what Burst records. The exporter installs
//! its recorder into the `metrics` crate it depends on; if Burst calls another
//! version of that crate, every counter goes to a facade with no recorder and
//! `/metrics` renders nothing. Its own test binary: the recorder is global.

use axum::{Router, body::Body, http::Request, middleware, routing::get};
use tower::ServiceExt;

#[tokio::test]
async fn a_request_burst_records_appears_on_the_metrics_endpoint() {
    let handle = burst_server::metrics::install();
    let app = Router::new()
        .route("/probe", get(|| async { "ok" }))
        .layer(middleware::from_fn(burst_server::metrics::http_metrics));

    app.oneshot(Request::get("/probe").body(Body::empty()).unwrap())
        .await
        .unwrap();

    let text = handle.render();
    assert!(
        text.contains(burst_server::metrics::HTTP_REQUESTS_TOTAL)
            && text.contains("path=\"/probe\""),
        "the exporter rendered no request counter:\n{text}"
    );
}
