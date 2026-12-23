//! `GET /api/limits`: the limits this server applies to what a client sends,
//! so the web client can check a message before sending it.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::AppState;
use crate::api::extractors::AuthUser;

pub fn router() -> Router<AppState> {
    Router::new().route("/limits", get(limits))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsResponse {
    pub max_file_size: u64,
    pub max_files_per_message: usize,
    pub max_message_size: u64,
}

async fn limits(_auth: AuthUser, State(state): State<AppState>) -> Json<LimitsResponse> {
    let storage = &state.config.storage;
    Json(LimitsResponse {
        max_file_size: storage.max_file_size,
        max_files_per_message: storage.max_files_per_message,
        max_message_size: storage.max_message_size,
    })
}
