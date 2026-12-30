pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod metrics;
pub mod push;
pub mod services;
pub mod storage;
pub mod telemetry;
pub mod web;
pub mod ws;

use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;

use tokio_util::sync::CancellationToken;
use ws::{Broker, EventBuffer, InProcessBroker, presence::PresenceState};

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: config::AppConfig,
    pub broker: Broker,
    pub event_buffer: Arc<EventBuffer>,
    pub presence: Arc<PresenceState>,
    pub storage: storage::Storage,
    pub metrics_handle: metrics::MetricsHandle,
    /// Triggered during graceful shutdown so WS handlers can send Close frames.
    pub shutdown: CancellationToken,
    /// Verifies bearer tokens; set when the authentication mode is `oidc`.
    pub oidc: Option<Arc<auth::oidc::OidcVerifier>>,
    /// Burst's own accounts and tokens; set when local accounts are enabled.
    pub local_auth: Option<Arc<auth::local::LocalAuth>>,
    /// Web push, when `push.enabled` (ADR-019).
    pub push: Option<Arc<push::Push>>,
}

impl AppState {
    /// Sets the verifier `oidc` mode authenticates requests with.
    pub fn with_oidc(mut self, verifier: auth::oidc::OidcVerifier) -> Self {
        self.oidc = Some(Arc::new(verifier));
        self
    }

    /// Enables sign-in with Burst's own accounts.
    pub fn with_local_auth(mut self, local: auth::local::LocalAuth) -> Self {
        self.local_auth = Some(Arc::new(local));
        self
    }

    pub fn with_push(mut self, push: push::Push) -> Self {
        self.push = Some(Arc::new(push));
        self
    }

    pub fn new(
        db: PgPool,
        config: config::AppConfig,
        storage: storage::Storage,
        metrics_handle: metrics::MetricsHandle,
        shutdown: CancellationToken,
    ) -> Self {
        let ws_config = &config.websocket;
        Self {
            db,
            broker: InProcessBroker::new(ws_config.broadcast_capacity),
            event_buffer: EventBuffer::new(ws_config.event_buffer_capacity),
            presence: PresenceState::new(),
            storage,
            metrics_handle,
            shutdown,
            config,
            oidc: None,
            local_auth: None,
            push: None,
        }
    }

    /// Create an AppState with a custom broker (e.g. PgNotifyBroker).
    pub fn with_broker(
        db: PgPool,
        config: config::AppConfig,
        storage: storage::Storage,
        metrics_handle: metrics::MetricsHandle,
        shutdown: CancellationToken,
        broker: Broker,
    ) -> Self {
        let ws_config = &config.websocket;
        Self {
            db,
            broker,
            event_buffer: EventBuffer::new(ws_config.event_buffer_capacity),
            presence: PresenceState::new(),
            storage,
            metrics_handle,
            shutdown,
            config,
            oidc: None,
            local_auth: None,
            push: None,
        }
    }
}

pub fn app_router(state: AppState) -> Router {
    use axum::middleware;

    let api_routes = Router::new()
        .merge(api::users::router())
        .merge(api::channels::router())
        .merge(api::search::router())
        .merge(api::attachments::router())
        .merge(api::admin::router())
        .merge(api::webhooks::router())
        .merge(api::version::router())
        .merge(api::limits::router())
        .merge(api::push::router())
        .merge(api::auth::router());

    Router::new()
        .nest("/api", api_routes)
        .merge(api::auth::well_known_router())
        .route("/ws", axum::routing::get(ws::handler::ws_handler))
        .layer(middleware::from_fn(metrics::http_metrics))
        .with_state(state.clone())
}

pub fn admin_router(state: AppState) -> Router {
    Router::new()
        .merge(api::health::router())
        .route(
            "/metrics",
            axum::routing::get(metrics::metrics_handler).with_state(state.metrics_handle.clone()),
        )
        .with_state(state)
}
