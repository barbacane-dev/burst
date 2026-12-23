//! What a gateway does at the edge, done by Burst in both tiers so the
//! standalone tier needs none (ADR-014): security headers on every response,
//! a request body limit, and CORS for the configured origins.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::config::Config;
use crate::error::ApiError;

/// The edge settings, from `[server]`.
#[derive(Debug, Clone)]
pub struct Edge {
    /// The largest request body accepted, in bytes.
    pub max_body_size: u64,
    /// Origins allowed to call the API from a browser. Each one passed
    /// [`crate::config::is_origin`].
    pub cors_allowed_origins: Vec<String>,
}

impl Edge {
    pub fn from_config(config: &Config) -> Self {
        Self {
            max_body_size: config.max_body_size(),
            cors_allowed_origins: config.server.cors_allowed_origins.clone(),
        }
    }
}

/// No framing, no content sniffing, only the origin as referrer across
/// origins, and no camera, microphone or location. The values nginx sets on
/// the web client's files in the gateway tier.
const SECURITY_HEADERS: [(HeaderName, &str); 4] = [
    (header::X_FRAME_OPTIONS, "DENY"),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "strict-origin-when-cross-origin"),
    (
        HeaderName::from_static("permissions-policy"),
        "camera=(), microphone=(), geolocation=()",
    ),
];

/// Wraps `router` in the edge layers. A layer covers only the routes present
/// when it is added, so `router` must already hold every route.
pub fn apply(router: Router, edge: &Edge) -> Router {
    // The last layer added runs first: the security headers reach every
    // response, preflight answers and refused bodies included.
    let router = router.layer(middleware::from_fn_with_state(
        edge.max_body_size,
        limit_body,
    ));
    let router = match cors(&edge.cors_allowed_origins) {
        Some(cors) => router.layer(cors),
        None => router,
    };
    router.layer(middleware::from_fn(security_headers))
}

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in SECURITY_HEADERS {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

/// Refuses a body over `limit` bytes: before reading it when its
/// `Content-Length` says so, and as it reaches the limit otherwise.
async fn limit_body(State(limit): State<u64>, request: Request, next: Next) -> Response {
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|length| length > limit) {
        return ApiError::PayloadTooLarge(format!(
            "the request body exceeds this server's limit of {limit} bytes"
        ))
        .into_response();
    }
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    next.run(request.map(|body| Body::new(http_body_util::Limited::new(body, limit))))
        .await
}

/// A body read by a handler that failed: 413 when the body went over a limit,
/// this layer's or the reader's own, 400 with `context` otherwise.
pub fn body_read_error<E: std::error::Error + 'static>(context: &str, error: E) -> ApiError {
    if is_body_over_limit(&error) {
        ApiError::PayloadTooLarge("the request body exceeds this server's limit".into())
    } else {
        ApiError::BadRequest(format!("{context}: {error}"))
    }
}

/// Whether `error`, or an error it wraps, is the body reaching the limit
/// [`apply`] sets.
fn is_body_over_limit(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(e) = current {
        if e.is::<http_body_util::LengthLimitError>() {
            return true;
        }
        current = e.source();
    }
    false
}

/// CORS for `origins`, or none when the list is empty. Credentials travel in
/// `Authorization`, never in cookies, so credentialed requests are not allowed.
fn cors(origins: &[String]) -> Option<CorsLayer> {
    let origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    if origins.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .max_age(Duration::from_secs(600)),
    )
}
