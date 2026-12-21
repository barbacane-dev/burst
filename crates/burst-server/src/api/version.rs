//! `GET /api/version`: which Burst, implementing which API, a client is talking
//! to (ADR-017).

use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::AppState;
use crate::api::extractors::AuthUser;

/// `info.version` of `specs/burst-api.yaml`, the API this build implements.
/// `spec_sync` fails when the two differ.
pub const API_VERSION: &str = "0.1.0";

pub fn router() -> Router<AppState> {
    Router::new().route("/version", get(version))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionResponse {
    version: &'static str,
    api_version: &'static str,
}

async fn version(_auth: AuthUser) -> Json<VersionResponse> {
    Json(VersionResponse {
        version: env!("CARGO_PKG_VERSION"),
        api_version: API_VERSION,
    })
}
