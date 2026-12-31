mod admin;

use std::path::PathBuf;
use std::time::Duration;

use burst_server::config::Config;
use burst_server::storage::{Storage, local::LocalStorage};
use burst_server::{AppState, admin_router, app_router, metrics, telemetry};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Minimal healthcheck subcommand for distroless Docker containers.
    // Tries a TCP connection to the admin port to verify the server is up.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        let addr =
            std::env::var("BURST_SERVER_ADMIN_LISTEN").unwrap_or_else(|_| "0.0.0.0:3001".into());
        let port = addr.rsplit_once(':').map(|(_, p)| p).unwrap_or("3001");
        let target = format!("127.0.0.1:{port}");
        match tokio::time::timeout(
            Duration::from_secs(3),
            tokio::net::TcpStream::connect(&target),
        )
        .await
        {
            Ok(Ok(_)) => return Ok(()),
            _ => std::process::exit(1),
        }
    }

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("admin") {
        let parsed = match args.get(2).map(String::as_str) {
            Some("create") => admin::parse(&args[3..]),
            _ => Err("the only admin command is create".into()),
        };
        let command = match parsed {
            Ok(command) => command,
            Err(e) => {
                eprintln!("{e}\n\n{}", admin::USAGE);
                std::process::exit(2);
            }
        };
        if let Err(e) = admin::run(command).await {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    // Config (loaded first so telemetry config is available for subscriber init)
    let config_path = std::env::args()
        .nth(1)
        .filter(|a| !a.starts_with('-'))
        .or_else(|| {
            std::env::args()
                .position(|a| a == "--config")
                .and_then(|i| std::env::args().nth(i + 1))
        })
        .map(PathBuf::from);

    let config = Config::load(config_path.as_deref())?;

    // Telemetry: OpenTelemetry tracer (optional, based on config)
    let tracer_provider = telemetry::init_tracer(&config.telemetry);

    // Logging: layered subscriber — JSON formatter + optional OTel layer
    let env_filter = EnvFilter::try_from_env("BURST_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,burst=debug,burst_server=debug"));
    let fmt_layer = tracing_subscriber::fmt::layer().json();

    let registry = tracing_subscriber::registry()
        .with(env_filter)
        .with(fmt_layer);

    if let Some(ref provider) = tracer_provider {
        use opentelemetry::trace::TracerProvider;
        let otel_layer = tracing_opentelemetry::layer().with_tracer(provider.tracer("burst"));
        registry.with(otel_layer).init();
    } else {
        registry.init();
    }

    tracing::info!(listen = %config.server.listen, admin = %config.server.admin_listen, "starting burst");

    // Metrics: Prometheus recorder
    let metrics_handle = metrics::install();

    // Database
    let pool = PgPoolOptions::new()
        .max_connections(config.database.max_connections)
        .connect(&config.database.url)
        .await?;

    tracing::info!("connected to database");

    // Run migrations
    sqlx::migrate!("../../migrations").run(&pool).await?;
    tracing::info!("migrations applied");

    // DB pool metrics (periodic gauge update)
    metrics::spawn_db_pool_metrics(pool.clone());

    let shutdown_token = CancellationToken::new();
    let shutdown_timeout = Duration::from_secs(config.server.shutdown_timeout_secs);

    let app_config = config.app_config();
    let storage = match app_config.storage.backend.as_str() {
        "gateway" => {
            let url = app_config
                .storage
                .gateway_url
                .as_deref()
                .expect("storage.gateway_url is required when backend = \"gateway\"");
            tracing::info!(
                gateway_url = url,
                "using gateway storage (S3 via Barbacane)"
            );
            let api_key = app_config.storage.gateway_api_key.clone();
            Storage::Gateway(burst_server::storage::gateway::GatewayStorage::new(
                url, api_key,
            ))
        }
        _ => {
            tracing::info!(path = %app_config.storage.local_path, "using local storage");
            Storage::Local(
                LocalStorage::new(std::path::PathBuf::from(&app_config.storage.local_path))
                    .expect("failed to initialise local storage"),
            )
        }
    };
    let state = if config.broker.backend == "pg_notify" {
        let broker = burst_server::ws::broker::PgNotifyBroker::new(
            pool.clone(),
            app_config.websocket.broadcast_capacity,
        )
        .await?;
        tracing::info!("using PG LISTEN/NOTIFY broker");
        AppState::with_broker(
            pool.clone(),
            app_config,
            storage,
            metrics_handle,
            shutdown_token.clone(),
            broker,
        )
    } else {
        AppState::new(
            pool.clone(),
            app_config,
            storage,
            metrics_handle,
            shutdown_token.clone(),
        )
    };
    let state = match (&config.auth.mode, &config.auth.oidc) {
        (burst_server::config::AuthMode::Oidc, Some(oidc)) => {
            if oidc.audience.is_none() {
                tracing::warn!(
                    "auth.oidc.audience is not set: any token the issuer signs is accepted, \
                     whichever application it was issued to"
                );
            }
            tracing::info!(issuer = %oidc.issuer_url, "authenticating bearer tokens (oidc mode)");
            let verifier = burst_server::auth::oidc::OidcVerifier::new(oidc.clone())?;
            let state = state.with_oidc(verifier);
            // Fetch the keys before the first request needs them; a failure here
            // is retried on demand.
            if let Some(verifier) = state.oidc.clone() {
                tokio::spawn(async move {
                    if let Err(e) = verifier.prefetch().await {
                        tracing::warn!(error = %e, "could not fetch the OIDC signing keys at startup");
                    }
                });
            }
            state
        }
        (burst_server::config::AuthMode::Oidc, None) => {
            tracing::info!(
                "no identity provider configured: accepting only the tokens Burst signs (oidc mode)"
            );
            state
        }
        (burst_server::config::AuthMode::TrustedHeaders, _) => {
            tracing::info!("trusting identity headers from the gateway (trusted-headers mode)");
            state
        }
    };
    let state = if config.auth.local.enabled {
        let local =
            burst_server::auth::local::LocalAuth::load(&pool, config.auth.local.clone()).await?;
        tracing::info!(issuer = %config.auth.local.issuer, "signing in with Burst accounts");
        if let Some(token) = local.setup_token().generated()
            && !burst_server::db::users::any_exist(&pool).await?
        {
            tracing::warn!(
                setup_token = token,
                "the instance has no user yet: create the first admin with this setup token, \
                 or with `burst admin create`"
            );
        }
        state.with_local_auth(local)
    } else {
        state
    };

    let state = if config.push.enabled {
        let push = burst_server::push::Push::load(&pool, config.push.clone()).await?;
        tracing::info!(hosts = ?config.push.endpoint_hosts, "sending web push");
        state.with_push(push)
    } else {
        tracing::info!("web push is off");
        state
    };

    // Background cleanup task for soft-deleted attachment files (ADR-011)
    let _cleanup_handle = burst_server::services::cleanup::spawn(
        pool.clone(),
        state.storage.clone(),
        Duration::from_secs(state.config.storage.cleanup_interval_secs),
        state.config.storage.cleanup_retention_days,
        shutdown_token.clone(),
    );

    // Background task: removes the connections of a node that stopped, so its
    // users do not stay online (ADR-004)
    let _presence_handle =
        burst_server::ws::presence::spawn_sweeper(state.clone(), shutdown_token.clone());

    // Background task: outgoing webhook delivery
    let _webhook_handle = tokio::spawn(burst_server::services::webhooks::outgoing_webhook_worker(
        state.clone(),
        shutdown_token.clone(),
    ));

    // Main server: the API, then the web client for every other path.
    let web = burst_server::web::Web::from_config(&config.web, &config.auth.local)?;
    if web.has_client().await {
        tracing::info!(root = ?config.web.root, "serving the web client");
    } else {
        tracing::info!("no web client in this build: serving the API only");
    }
    let app = app_router(state.clone()).merge(burst_server::web::router(web));
    let main_listener = TcpListener::bind(&config.server.listen).await?;
    tracing::info!(addr = %config.server.listen, "listening");

    // Admin server
    let admin = admin_router(state);
    let admin_listener = TcpListener::bind(&config.server.admin_listen).await?;
    tracing::info!(addr = %config.server.admin_listen, "admin listening");

    // Graceful shutdown signal: SIGINT (Ctrl+C) or SIGTERM
    let shutdown_signal = {
        let token = shutdown_token.clone();
        async move {
            let ctrl_c = tokio::signal::ctrl_c();

            #[cfg(unix)]
            let terminate = async {
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("failed to listen for SIGTERM")
                    .recv()
                    .await;
            };
            #[cfg(not(unix))]
            let terminate = std::future::pending::<()>();

            tokio::select! {
                _ = ctrl_c => {},
                () = terminate => {},
            }
            tracing::info!("shutdown signal received");
            // Notify WS handlers to send Close(1001) frames.
            token.cancel();
        }
    };

    // Run both servers with graceful shutdown
    let main_handle = tokio::spawn(
        axum::serve(
            main_listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown({
            let token = shutdown_token.clone();
            async move { token.cancelled().await }
        })
        .into_future(),
    );
    let admin_handle = tokio::spawn(
        axum::serve(admin_listener, admin)
            .with_graceful_shutdown({
                let token = shutdown_token.clone();
                async move { token.cancelled().await }
            })
            .into_future(),
    );

    // Wait for shutdown signal
    shutdown_signal.await;

    // Wait for servers to drain in-flight requests (with timeout)
    tracing::info!(
        timeout_secs = shutdown_timeout.as_secs(),
        "draining connections"
    );
    let _ = tokio::time::timeout(shutdown_timeout, async {
        let _ = main_handle.await;
        let _ = admin_handle.await;
    })
    .await;

    // Close DB pool
    pool.close().await;
    tracing::info!("database pool closed");

    // Flush OTel spans before exit
    telemetry::shutdown(tracer_provider);
    tracing::info!("shutdown complete");

    Ok(())
}
