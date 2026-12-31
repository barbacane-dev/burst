use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub websocket: WebSocketConfig,
    #[serde(default)]
    pub telemetry: TelemetryConfig,
    #[serde(default)]
    pub broker: BrokerConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub web: WebConfig,
    #[serde(default)]
    pub push: PushConfig,
}

/// Web push to the browsers members subscribe (ADR-019).
#[derive(Debug, Clone, Deserialize)]
pub struct PushConfig {
    /// Whether Burst offers push subscriptions and sends pushes.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether a push carries the message text. Without it, a notification
    /// names the author and the channel only.
    #[serde(default = "default_true")]
    pub message_text: bool,
    /// The hosts Burst sends pushes to, each matching itself and its
    /// subdomains. A member chooses the endpoint, so this list keeps pushes
    /// from reaching any other host. HTTPS only, except to a listed loopback
    /// address.
    #[serde(default = "default_push_endpoint_hosts")]
    pub endpoint_hosts: Vec<String>,
    /// The contact push services see in each request (RFC 8292 `sub`): a
    /// `mailto:` or `https:` URI. Unset, it is the instance's address the
    /// browser subscribed from.
    #[serde(default)]
    pub contact: Option<String>,
}

impl Default for PushConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            message_text: true,
            endpoint_hosts: default_push_endpoint_hosts(),
            contact: None,
        }
    }
}

/// The push services of Chrome and the browsers built on it, Firefox, Safari
/// and Edge.
fn default_push_endpoint_hosts() -> Vec<String> {
    [
        "fcm.googleapis.com",
        "push.services.mozilla.com",
        "push.apple.com",
        "notify.windows.com",
    ]
    .map(String::from)
    .to_vec()
}

/// The web client Burst serves, and the settings `/env.js` hands it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct WebConfig {
    /// A directory holding a built web client (`ui/dist`), served instead of
    /// the one compiled into the binary.
    #[serde(default)]
    pub root: Option<String>,
    /// The identity provider the client signs users in with.
    #[serde(default)]
    pub oidc_authority: Option<String>,
    #[serde(default)]
    pub oidc_client_id: Option<String>,
    #[serde(default)]
    pub oidc_redirect_uri: Option<String>,
    #[serde(default)]
    pub oidc_scope: Option<String>,
}

/// How Burst establishes the caller's identity (ADR-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthMode {
    /// Burst verifies the caller's bearer token against an OIDC issuer itself.
    /// `X-Auth-*` headers are ignored.
    #[default]
    Oidc,
    /// Identity comes from the `X-Auth-*` headers a gateway sets, and is
    /// accepted only from a peer in `trusted_proxies`.
    TrustedHeaders,
}

impl std::str::FromStr for AuthMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "oidc" => Ok(Self::Oidc),
            "trusted-headers" => Ok(Self::TrustedHeaders),
            other => Err(format!("'{other}' is not oidc or trusted-headers")),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthConfig {
    #[serde(default)]
    pub mode: AuthMode,
    /// Peers whose `X-Auth-*` headers are believed, as single addresses or CIDR
    /// ranges. Required in `trusted-headers` mode: the headers name the caller,
    /// so anything able to reach Burst directly could otherwise claim any
    /// identity, and any role.
    #[serde(default)]
    pub trusted_proxies: Vec<String>,
    /// The identity provider whose tokens Burst accepts. In `oidc` mode it is
    /// required unless local accounts are enabled.
    #[serde(default)]
    pub oidc: Option<OidcConfig>,
    /// Burst's own accounts and the access tokens it signs for them (ADR-015).
    #[serde(default)]
    pub local: LocalAccountsConfig,
    /// Groups an identity from the identity provider must hold one of to use
    /// Burst. Empty, every authenticated identity may. Burst accounts and API
    /// keys are not checked.
    #[serde(default)]
    pub required_groups: Vec<String>,
    /// Groups that make an identity from the identity provider an admin.
    #[serde(default = "default_admin_groups")]
    pub admin_groups: Vec<String>,
    /// Groups that make such an identity an integrator, unless it is an admin.
    #[serde(default = "default_integrator_groups")]
    pub integrator_groups: Vec<String>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            mode: AuthMode::default(),
            trusted_proxies: Vec::new(),
            oidc: None,
            local: LocalAccountsConfig::default(),
            required_groups: Vec::new(),
            admin_groups: default_admin_groups(),
            integrator_groups: default_integrator_groups(),
        }
    }
}

fn default_admin_groups() -> Vec<String> {
    vec!["admin".into()]
}

fn default_integrator_groups() -> Vec<String> {
    vec!["integrator".into()]
}

/// Sign-in with a Burst username and password (ADR-015).
#[derive(Debug, Clone, Deserialize)]
pub struct LocalAccountsConfig {
    /// Serves `/api/auth/*` and accepts the access tokens Burst signs.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// The `iss` claim of the access tokens Burst signs, and the issuer its
    /// discovery document names. A gateway verifying them names it too, and
    /// its `oidc-auth` takes only a URI there.
    #[serde(default = "default_local_issuer")]
    pub issuer: String,
    #[serde(default = "default_access_token_ttl_secs")]
    pub access_token_ttl_secs: u64,
    /// A session ends when its refresh token goes this long without being used.
    #[serde(default = "default_refresh_token_ttl_secs")]
    pub refresh_token_ttl_secs: u64,
    /// Failed sign-ins for one username within `failed_login_window_secs`
    /// before further attempts for it are refused until the window passes.
    #[serde(default = "default_max_failed_logins")]
    pub max_failed_logins: u32,
    #[serde(default = "default_failed_login_window_secs")]
    pub failed_login_window_secs: u64,
    /// Marks the refresh token cookie `Secure`, so browsers send it over HTTPS
    /// only. Off for an instance served over plain HTTP.
    #[serde(default = "default_true")]
    pub secure_cookie: bool,
    /// Lets anyone who reaches the instance create a member account, without
    /// an invitation.
    #[serde(default)]
    pub open_registration: bool,
    /// The token the first-run bootstrap asks for. When absent, Burst
    /// generates one at each start and logs it while the instance has no user.
    #[serde(default)]
    pub setup_token: Option<String>,
}

impl Default for LocalAccountsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            issuer: default_local_issuer(),
            access_token_ttl_secs: default_access_token_ttl_secs(),
            refresh_token_ttl_secs: default_refresh_token_ttl_secs(),
            max_failed_logins: default_max_failed_logins(),
            failed_login_window_secs: default_failed_login_window_secs(),
            secure_cookie: true,
            open_registration: false,
            setup_token: None,
        }
    }
}

/// The length bounds of a configured setup token, in characters.
pub const SETUP_TOKEN_LENGTH: std::ops::RangeInclusive<usize> = 16..=256;

fn default_true() -> bool {
    true
}

fn default_local_issuer() -> String {
    "urn:burst".into()
}

/// Whether `value` is an absolute URI: a scheme, a colon and the rest, with no
/// whitespace or control characters.
/// A `mailto:` address or an `https:` URL, the contacts RFC 8292 names.
fn is_push_contact(value: &str) -> bool {
    match value.split_once(':') {
        Some(("mailto", address)) => {
            address.contains('@') && !address.contains(char::is_whitespace)
        }
        Some(("https", _)) => reqwest::Url::parse(value).is_ok_and(|url| url.host_str().is_some()),
        _ => false,
    }
}

fn is_absolute_uri(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    let mut scheme = scheme.chars();
    scheme.next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && !rest.is_empty()
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn default_access_token_ttl_secs() -> u64 {
    15 * 60
}

fn default_refresh_token_ttl_secs() -> u64 {
    7 * 24 * 60 * 60
}

fn default_max_failed_logins() -> u32 {
    5
}

fn default_failed_login_window_secs() -> u64 {
    15 * 60
}

/// Token validation settings for `oidc` mode. Each one means what the same
/// setting of Barbacane's `oidc-auth` plugin means, so both tiers accept the
/// same tokens and derive the same consumer and groups from them.
#[derive(Debug, Clone, Deserialize)]
pub struct OidcConfig {
    /// Where `.well-known/openid-configuration` is served. `https`, or `http`
    /// to a loopback address.
    pub issuer_url: String,
    /// Required in the token's `aud` claim. Unset, any audience is accepted.
    #[serde(default)]
    pub audience: Option<String>,
    /// The `iss` claim expected, when it differs from the issuer the discovery
    /// document names (an identity provider reached by an internal address).
    #[serde(default)]
    pub issuer_override: Option<String>,
    /// The claim holding the caller's groups: a name or a JSON Pointer such as
    /// `/realm_access/roles`. Unset, the groups are the `scope` claim's words.
    #[serde(default)]
    pub groups_claim: Option<String>,
    /// Splits a string-valued groups claim. Unset, such a claim is one group.
    #[serde(default)]
    pub groups_claim_separator: Option<String>,
    #[serde(default = "default_clock_skew_secs")]
    pub clock_skew_secs: u64,
    /// How long a fetched key set is used before it is fetched again.
    #[serde(default = "default_jwks_refresh_secs")]
    pub jwks_refresh_secs: u64,
    #[serde(default = "default_oidc_http_timeout_secs")]
    pub http_timeout_secs: u64,
}

impl OidcConfig {
    pub fn new(issuer_url: impl Into<String>) -> Self {
        Self {
            issuer_url: issuer_url.into(),
            audience: None,
            issuer_override: None,
            groups_claim: None,
            groups_claim_separator: None,
            clock_skew_secs: default_clock_skew_secs(),
            jwks_refresh_secs: default_jwks_refresh_secs(),
            http_timeout_secs: default_oidc_http_timeout_secs(),
        }
    }
}

fn default_clock_skew_secs() -> u64 {
    60
}

fn default_jwks_refresh_secs() -> u64 {
    300
}

fn default_oidc_http_timeout_secs() -> u64 {
    5
}

/// Whether Burst may fetch from `url`: `https`, or `http` to a loopback host,
/// so a discovery document or key set never travels unauthenticated over a
/// network.
pub fn is_permitted_idp_url(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    match url.scheme() {
        "https" => url.host_str().is_some(),
        "http" => url.host_str().is_some_and(|host| {
            let host = host.trim_start_matches('[').trim_end_matches(']');
            host == "localhost"
                || host
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        }),
        _ => false,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_listen")]
    pub listen: String,
    #[serde(default = "default_admin_listen")]
    pub admin_listen: String,
    #[serde(default = "default_shutdown_timeout")]
    pub shutdown_timeout_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            admin_listen: default_admin_listen(),
            shutdown_timeout_secs: default_shutdown_timeout(),
        }
    }
}

fn default_shutdown_timeout() -> u64 {
    30
}

fn default_listen() -> String {
    "0.0.0.0:3000".into()
}

fn default_admin_listen() -> String {
    "0.0.0.0:3001".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    pub url: String,
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,
}

fn default_max_connections() -> u32 {
    20
}

/// Subset of config passed into AppState (no secrets like DB URL).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub storage: StorageConfig,
    pub websocket: WebSocketConfig,
    pub auth: AuthConfig,
    pub push: PushConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebSocketConfig {
    /// Capacity of the broadcast channel (events in-flight to all connections).
    #[serde(default = "default_broadcast_capacity")]
    pub broadcast_capacity: usize,
    /// Size of the ring buffer used for gap-fill on reconnect.
    #[serde(default = "default_event_buffer_capacity")]
    pub event_buffer_capacity: usize,
    /// How often an open socket checks that its credential still holds: the
    /// user is not deactivated, the Burst session is live, the API key is not
    /// revoked. A socket whose credential no longer holds is closed.
    #[serde(default = "default_session_check_secs")]
    pub session_check_secs: u64,
}

impl Default for WebSocketConfig {
    fn default() -> Self {
        Self {
            broadcast_capacity: default_broadcast_capacity(),
            event_buffer_capacity: default_event_buffer_capacity(),
            session_check_secs: default_session_check_secs(),
        }
    }
}

fn default_broadcast_capacity() -> usize {
    1024
}

fn default_event_buffer_capacity() -> usize {
    500
}

fn default_session_check_secs() -> u64 {
    30
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelemetryConfig {
    /// OpenTelemetry OTLP endpoint (e.g. "http://otel-collector:4317").
    /// Empty or absent = tracing disabled.
    #[serde(default)]
    pub otlp_endpoint: Option<String>,
    /// Trace sampling rate: 1.0 = all, 0.1 = 10%, 0.0 = disabled.
    #[serde(default = "default_trace_sample_rate")]
    pub trace_sample_rate: f64,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            otlp_endpoint: None,
            trace_sample_rate: default_trace_sample_rate(),
        }
    }
}

fn default_trace_sample_rate() -> f64 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct BrokerConfig {
    /// Broker backend: "in_process" (default, single-node) or "pg_notify" (multi-node).
    #[serde(default = "default_broker_backend")]
    pub backend: String,
}

impl Default for BrokerConfig {
    fn default() -> Self {
        Self {
            backend: default_broker_backend(),
        }
    }
}

fn default_broker_backend() -> String {
    "in_process".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct StorageConfig {
    /// Storage backend: "local" (default) or "gateway" (S3 via Barbacane).
    #[serde(default = "default_storage_backend")]
    pub backend: String,
    #[serde(default = "default_local_path")]
    pub local_path: String,
    /// Barbacane S3 sidecar URL (e.g. "http://localhost:8081").
    /// Required when backend = "gateway".
    #[serde(default)]
    pub gateway_url: Option<String>,
    /// API key for authenticating to the S3 sidecar (X-Storage-Key header).
    #[serde(default)]
    pub gateway_api_key: Option<String>,
    #[serde(default = "default_max_file_size")]
    pub max_file_size: u64,
    #[serde(default = "default_max_files_per_message")]
    pub max_files_per_message: usize,
    /// Largest export archive, in bytes. Behind the gateway it is also the
    /// largest response the gateway relays, so a finished export downloads.
    #[serde(default = "default_max_export_size")]
    pub max_export_size: u64,
    /// Largest message, its files and text together, in bytes. The gateway's
    /// request limit (`--max-body-size`) must be at least this.
    #[serde(default = "default_max_message_size")]
    pub max_message_size: u64,
    #[serde(default = "default_blocked_extensions")]
    pub blocked_extensions: Vec<String>,
    /// Interval in seconds between cleanup runs for soft-deleted attachments.
    #[serde(default = "default_cleanup_interval")]
    pub cleanup_interval_secs: u64,
    /// Number of days after soft-delete before attachment files are removed.
    #[serde(default = "default_cleanup_retention")]
    pub cleanup_retention_days: i64,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: default_storage_backend(),
            local_path: default_local_path(),
            gateway_url: None,
            gateway_api_key: None,
            max_file_size: default_max_file_size(),
            max_files_per_message: default_max_files_per_message(),
            max_export_size: default_max_export_size(),
            max_message_size: default_max_message_size(),
            blocked_extensions: default_blocked_extensions(),
            cleanup_interval_secs: default_cleanup_interval(),
            cleanup_retention_days: default_cleanup_retention(),
        }
    }
}

fn default_cleanup_interval() -> u64 {
    3600 // 1 hour
}

fn default_cleanup_retention() -> i64 {
    30 // 30 days
}

fn default_storage_backend() -> String {
    "local".into()
}

fn default_local_path() -> String {
    "./uploads".into()
}

fn default_max_file_size() -> u64 {
    20 * 1024 * 1024 // 20 MB
}

fn default_max_message_size() -> u64 {
    25 * 1024 * 1024
}

fn default_max_files_per_message() -> usize {
    10
}

fn default_max_export_size() -> u64 {
    100 * 1024 * 1024
}

fn default_blocked_extensions() -> Vec<String> {
    ["exe", "bat", "sh", "msi", "cmd", "ps1"]
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let mut config = if let Some(path) = path {
            let contents = std::fs::read_to_string(path)
                .map_err(|e| ConfigError::ReadFile(path.display().to_string(), e))?;
            toml::from_str(&contents).map_err(ConfigError::Parse)?
        } else {
            // Try default path, fall back to env-only config
            match std::fs::read_to_string("burst.toml") {
                Ok(contents) => toml::from_str(&contents).map_err(ConfigError::Parse)?,
                Err(_) => Config {
                    server: ServerConfig::default(),
                    database: DatabaseConfig {
                        url: String::new(),
                        max_connections: default_max_connections(),
                    },
                    storage: StorageConfig::default(),
                    websocket: WebSocketConfig::default(),
                    telemetry: TelemetryConfig::default(),
                    broker: BrokerConfig::default(),
                    auth: AuthConfig::default(),
                    web: WebConfig::default(),
                    push: PushConfig::default(),
                },
            }
        };

        apply_env(&mut config)?;
        config.validate()?;

        Ok(config)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.database.url.is_empty() {
            return Err(ConfigError::Missing("database.url (or BURST_DATABASE_URL)"));
        }
        if self.websocket.session_check_secs == 0 {
            return Err(ConfigError::Invalid(
                "websocket.session_check_secs must be at least 1".into(),
            ));
        }
        // Fail closed: an empty list in trusted-headers mode would believe the
        // identity headers from every peer.
        if self.auth.mode == AuthMode::TrustedHeaders && self.auth.trusted_proxies.is_empty() {
            return Err(ConfigError::Missing(
                "auth.trusted_proxies (or BURST_AUTH_TRUSTED_PROXIES) is required in \
                 trusted-headers mode, as a comma-separated list of addresses or CIDR ranges",
            ));
        }
        if self.auth.mode == AuthMode::Oidc {
            let issuer = self
                .auth
                .oidc
                .as_ref()
                .map(|o| o.issuer_url.as_str())
                .unwrap_or_default();
            if issuer.is_empty() && !self.auth.local.enabled {
                return Err(ConfigError::Missing(
                    "auth.oidc.issuer_url (or BURST_AUTH_OIDC_ISSUER_URL) is required in oidc \
                     mode, the default, when local accounts are disabled; behind a gateway, set \
                     auth.mode (or BURST_AUTH_MODE) to trusted-headers",
                ));
            }
            if !issuer.is_empty() && !is_permitted_idp_url(issuer) {
                return Err(ConfigError::Invalid(format!(
                    "auth.oidc.issuer_url '{issuer}' must be an https URL, or http to a loopback \
                     address"
                )));
            }
        }
        if self.storage.max_message_size < self.storage.max_file_size {
            return Err(ConfigError::Invalid(format!(
                "storage.max_message_size ({}) is smaller than storage.max_file_size ({}): no \
                 message could carry a file of the maximum size",
                self.storage.max_message_size, self.storage.max_file_size
            )));
        }
        if !matches!(self.broker.backend.as_str(), "in_process" | "pg_notify") {
            return Err(ConfigError::Invalid(format!(
                "broker.backend '{}' is not in_process or pg_notify",
                self.broker.backend
            )));
        }
        if self.storage.max_export_size < self.storage.max_file_size {
            return Err(ConfigError::Invalid(format!(
                "storage.max_export_size ({}) is below storage.max_file_size ({}): an export \
                 holding one file of the largest size could never finish",
                self.storage.max_export_size, self.storage.max_file_size
            )));
        }
        let local = &self.auth.local;
        if local.enabled {
            if !is_absolute_uri(&local.issuer) {
                return Err(ConfigError::Invalid(format!(
                    "auth.local.issuer (or BURST_AUTH_LOCAL_ISSUER) '{}' must be a URI, such as \
                     urn:burst or https://chat.example.com",
                    local.issuer
                )));
            }
            for (name, value) in [
                (
                    "auth.local.access_token_ttl_secs",
                    local.access_token_ttl_secs,
                ),
                (
                    "auth.local.refresh_token_ttl_secs",
                    local.refresh_token_ttl_secs,
                ),
                (
                    "auth.local.failed_login_window_secs",
                    local.failed_login_window_secs,
                ),
            ] {
                if value == 0 {
                    return Err(ConfigError::Invalid(format!("{name} must be at least 1")));
                }
            }
            if local.max_failed_logins == 0 {
                return Err(ConfigError::Invalid(
                    "auth.local.max_failed_logins must be at least 1".into(),
                ));
            }
            if let Some(token) = &local.setup_token
                && !SETUP_TOKEN_LENGTH.contains(&token.chars().count())
            {
                return Err(ConfigError::Invalid(format!(
                    "auth.local.setup_token (or BURST_AUTH_LOCAL_SETUP_TOKEN) must have {} to {} \
                     characters",
                    SETUP_TOKEN_LENGTH.start(),
                    SETUP_TOKEN_LENGTH.end()
                )));
            }
        }
        if let Some(contact) = &self.push.contact
            && !is_push_contact(contact)
        {
            return Err(ConfigError::Invalid(format!(
                "push.contact (or BURST_PUSH_CONTACT) '{contact}' must be a mailto: or https: URI"
            )));
        }
        for host in &self.push.endpoint_hosts {
            let ipv6 = host.parse::<std::net::Ipv6Addr>().is_ok();
            if host.is_empty() || (!ipv6 && host.contains(['/', ':', ' '])) {
                return Err(ConfigError::Invalid(format!(
                    "push.endpoint_hosts entry '{host}' is not a host name or IP address"
                )));
            }
        }
        for entry in &self.auth.trusted_proxies {
            if !crate::api::trusted_peer::is_valid_entry(entry) {
                return Err(ConfigError::Invalid(format!(
                    "auth.trusted_proxies entry '{entry}' is not an IP address or CIDR range"
                )));
            }
        }
        Ok(())
    }

    pub fn app_config(&self) -> AppConfig {
        AppConfig {
            storage: self.storage.clone(),
            websocket: self.websocket.clone(),
            auth: self.auth.clone(),
            push: self.push.clone(),
        }
    }
}

fn apply_env(config: &mut Config) -> Result<(), ConfigError> {
    apply_overrides(config, |name| std::env::var(name).ok())
}

/// Applies each `BURST_*` override `var` returns. Split from `apply_env` so
/// tests can supply the variables without touching the process environment.
/// A number that does not parse is an error, not a silently kept default.
fn apply_overrides(
    config: &mut Config,
    var: impl Fn(&str) -> Option<String>,
) -> Result<(), ConfigError> {
    fn parsed<T: std::str::FromStr>(
        name: &str,
        value: Option<String>,
    ) -> Result<Option<T>, ConfigError> {
        value
            .map(|v| {
                v.trim().parse().map_err(|_| {
                    ConfigError::Invalid(format!("{name} '{v}' is not a valid number"))
                })
            })
            .transpose()
    }

    if let Some(v) = var("BURST_SERVER_LISTEN") {
        config.server.listen = v;
    }
    if let Some(v) = var("BURST_SERVER_ADMIN_LISTEN") {
        config.server.admin_listen = v;
    }
    if let Some(n) = parsed(
        "BURST_SERVER_SHUTDOWN_TIMEOUT_SECS",
        var("BURST_SERVER_SHUTDOWN_TIMEOUT_SECS"),
    )? {
        config.server.shutdown_timeout_secs = n;
    }
    if let Some(v) = var("BURST_DATABASE_URL") {
        config.database.url = v;
    }
    if let Some(n) = parsed(
        "BURST_DATABASE_MAX_CONNECTIONS",
        var("BURST_DATABASE_MAX_CONNECTIONS"),
    )? {
        config.database.max_connections = n;
    }
    if let Some(v) = var("BURST_AUTH_TRUSTED_PROXIES") {
        config.auth.trusted_proxies = comma_list(&v);
    }
    if let Some(v) = var("BURST_AUTH_REQUIRED_GROUPS") {
        config.auth.required_groups = comma_list(&v);
    }
    if let Some(v) = var("BURST_AUTH_ADMIN_GROUPS") {
        config.auth.admin_groups = comma_list(&v);
    }
    if let Some(v) = var("BURST_AUTH_INTEGRATOR_GROUPS") {
        config.auth.integrator_groups = comma_list(&v);
    }
    if let Some(v) = var("BURST_AUTH_MODE") {
        config.auth.mode = v
            .parse()
            .map_err(|e| ConfigError::Invalid(format!("BURST_AUTH_MODE: {e}")))?;
    }
    apply_oidc_overrides(config, &var)?;
    if let Some(v) = var("BURST_AUTH_LOCAL_ENABLED") {
        config.auth.local.enabled = v.trim().parse().map_err(|_| {
            ConfigError::Invalid(format!(
                "BURST_AUTH_LOCAL_ENABLED '{v}' is not true or false"
            ))
        })?;
    }
    if let Some(v) = var("BURST_AUTH_LOCAL_ISSUER") {
        config.auth.local.issuer = v;
    }
    if let Some(n) = parsed(
        "BURST_AUTH_LOCAL_ACCESS_TOKEN_TTL_SECS",
        var("BURST_AUTH_LOCAL_ACCESS_TOKEN_TTL_SECS"),
    )? {
        config.auth.local.access_token_ttl_secs = n;
    }
    if let Some(n) = parsed(
        "BURST_AUTH_LOCAL_REFRESH_TOKEN_TTL_SECS",
        var("BURST_AUTH_LOCAL_REFRESH_TOKEN_TTL_SECS"),
    )? {
        config.auth.local.refresh_token_ttl_secs = n;
    }
    if let Some(n) = parsed(
        "BURST_AUTH_LOCAL_MAX_FAILED_LOGINS",
        var("BURST_AUTH_LOCAL_MAX_FAILED_LOGINS"),
    )? {
        config.auth.local.max_failed_logins = n;
    }
    if let Some(n) = parsed(
        "BURST_AUTH_LOCAL_FAILED_LOGIN_WINDOW_SECS",
        var("BURST_AUTH_LOCAL_FAILED_LOGIN_WINDOW_SECS"),
    )? {
        config.auth.local.failed_login_window_secs = n;
    }
    if let Some(v) = var("BURST_AUTH_LOCAL_OPEN_REGISTRATION") {
        config.auth.local.open_registration = v.trim().parse().map_err(|_| {
            ConfigError::Invalid(format!(
                "BURST_AUTH_LOCAL_OPEN_REGISTRATION '{v}' is not true or false"
            ))
        })?;
    }
    if let Some(v) = var("BURST_AUTH_LOCAL_SECURE_COOKIE") {
        config.auth.local.secure_cookie = v.trim().parse().map_err(|_| {
            ConfigError::Invalid(format!(
                "BURST_AUTH_LOCAL_SECURE_COOKIE '{v}' is not true or false"
            ))
        })?;
    }
    // Empty means unset, as a compose file's `${VAR:-}` passes it.
    if let Some(v) = var("BURST_AUTH_LOCAL_SETUP_TOKEN") {
        config.auth.local.setup_token = Some(v).filter(|v| !v.is_empty());
    }
    if let Some(v) = var("BURST_BROKER_BACKEND") {
        config.broker.backend = v;
    }
    if let Some(v) = var("BURST_STORAGE_BACKEND") {
        config.storage.backend = v;
    }
    if let Some(v) = var("BURST_STORAGE_LOCAL_PATH") {
        config.storage.local_path = v;
    }
    if let Some(v) = var("BURST_STORAGE_GATEWAY_URL") {
        config.storage.gateway_url = Some(v);
    }
    if let Some(v) = var("BURST_STORAGE_GATEWAY_API_KEY") {
        config.storage.gateway_api_key = Some(v);
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_MAX_FILE_SIZE",
        var("BURST_STORAGE_MAX_FILE_SIZE"),
    )? {
        config.storage.max_file_size = n;
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_MAX_FILES_PER_MESSAGE",
        var("BURST_STORAGE_MAX_FILES_PER_MESSAGE"),
    )? {
        config.storage.max_files_per_message = n;
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_MAX_EXPORT_SIZE",
        var("BURST_STORAGE_MAX_EXPORT_SIZE"),
    )? {
        config.storage.max_export_size = n;
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_MAX_MESSAGE_SIZE",
        var("BURST_STORAGE_MAX_MESSAGE_SIZE"),
    )? {
        config.storage.max_message_size = n;
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_CLEANUP_INTERVAL_SECS",
        var("BURST_STORAGE_CLEANUP_INTERVAL_SECS"),
    )? {
        config.storage.cleanup_interval_secs = n;
    }
    if let Some(n) = parsed(
        "BURST_STORAGE_CLEANUP_RETENTION_DAYS",
        var("BURST_STORAGE_CLEANUP_RETENTION_DAYS"),
    )? {
        config.storage.cleanup_retention_days = n;
    }
    if let Some(n) = parsed(
        "BURST_WEBSOCKET_BROADCAST_CAPACITY",
        var("BURST_WEBSOCKET_BROADCAST_CAPACITY"),
    )? {
        config.websocket.broadcast_capacity = n;
    }
    if let Some(n) = parsed(
        "BURST_WEBSOCKET_EVENT_BUFFER_CAPACITY",
        var("BURST_WEBSOCKET_EVENT_BUFFER_CAPACITY"),
    )? {
        config.websocket.event_buffer_capacity = n;
    }
    if let Some(n) = parsed(
        "BURST_WEBSOCKET_SESSION_CHECK_SECS",
        var("BURST_WEBSOCKET_SESSION_CHECK_SECS"),
    )? {
        config.websocket.session_check_secs = n;
    }
    let text = |name: &str| var(name).map(|v| Some(v).filter(|v| !v.is_empty()));
    if let Some(v) = text("BURST_WEB_ROOT") {
        config.web.root = v;
    }
    if let Some(v) = text("BURST_WEB_OIDC_AUTHORITY") {
        config.web.oidc_authority = v;
    }
    if let Some(v) = text("BURST_WEB_OIDC_CLIENT_ID") {
        config.web.oidc_client_id = v;
    }
    if let Some(v) = text("BURST_WEB_OIDC_REDIRECT_URI") {
        config.web.oidc_redirect_uri = v;
    }
    if let Some(v) = text("BURST_WEB_OIDC_SCOPE") {
        config.web.oidc_scope = v;
    }
    for (name, field) in [
        ("BURST_PUSH_ENABLED", &mut config.push.enabled),
        ("BURST_PUSH_MESSAGE_TEXT", &mut config.push.message_text),
    ] {
        if let Some(v) = var(name) {
            *field = v
                .trim()
                .parse()
                .map_err(|_| ConfigError::Invalid(format!("{name} '{v}' is not true or false")))?;
        }
    }
    if let Some(v) = var("BURST_PUSH_ENDPOINT_HOSTS") {
        config.push.endpoint_hosts = v
            .split(',')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
    }
    if let Some(v) = text("BURST_PUSH_CONTACT") {
        config.push.contact = v;
    }
    if let Some(v) = var("BURST_TELEMETRY_OTLP_ENDPOINT") {
        config.telemetry.otlp_endpoint = Some(v).filter(|e| !e.is_empty());
    }
    if let Some(n) = parsed(
        "BURST_TELEMETRY_TRACE_SAMPLE_RATE",
        var("BURST_TELEMETRY_TRACE_SAMPLE_RATE"),
    )? {
        config.telemetry.trace_sample_rate = n;
    }
    Ok(())
}

/// The non-empty, trimmed entries of a comma-separated list.
fn comma_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
        .collect()
}

/// The `BURST_AUTH_OIDC_*` overrides. Any of them creates the `[auth.oidc]`
/// section when the file has none; validation then requires its issuer.
fn apply_oidc_overrides(
    config: &mut Config,
    var: &impl Fn(&str) -> Option<String>,
) -> Result<(), ConfigError> {
    fn number(name: &str, value: String) -> Result<u64, ConfigError> {
        value
            .parse()
            .map_err(|_| ConfigError::Invalid(format!("{name}: '{value}' is not a number")))
    }
    fn oidc(config: &mut Config) -> &mut OidcConfig {
        config
            .auth
            .oidc
            .get_or_insert_with(|| OidcConfig::new(String::new()))
    }
    let text = |name: &str| var(name).map(|v| Some(v).filter(|v| !v.is_empty()));

    if let Some(v) = var("BURST_AUTH_OIDC_ISSUER_URL") {
        oidc(config).issuer_url = v;
    }
    if let Some(v) = text("BURST_AUTH_OIDC_AUDIENCE") {
        oidc(config).audience = v;
    }
    if let Some(v) = text("BURST_AUTH_OIDC_ISSUER_OVERRIDE") {
        oidc(config).issuer_override = v;
    }
    if let Some(v) = text("BURST_AUTH_OIDC_GROUPS_CLAIM") {
        oidc(config).groups_claim = v;
    }
    if let Some(v) = text("BURST_AUTH_OIDC_GROUPS_CLAIM_SEPARATOR") {
        oidc(config).groups_claim_separator = v;
    }
    if let Some(v) = var("BURST_AUTH_OIDC_CLOCK_SKEW_SECS") {
        oidc(config).clock_skew_secs = number("BURST_AUTH_OIDC_CLOCK_SKEW_SECS", v)?;
    }
    if let Some(v) = var("BURST_AUTH_OIDC_JWKS_REFRESH_SECS") {
        oidc(config).jwks_refresh_secs = number("BURST_AUTH_OIDC_JWKS_REFRESH_SECS", v)?;
    }
    if let Some(v) = var("BURST_AUTH_OIDC_HTTP_TIMEOUT_SECS") {
        oidc(config).http_timeout_secs = number("BURST_AUTH_OIDC_HTTP_TIMEOUT_SECS", v)?;
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read config file {0}: {1}")]
    ReadFile(String, std::io::Error),
    #[error("failed to parse config: {0}")]
    Parse(toml::de::Error),
    #[error("missing required config: {0}")]
    Missing(&'static str),
    #[error("invalid config: {0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn base() -> Config {
        Config {
            server: ServerConfig::default(),
            database: DatabaseConfig {
                url: "postgres://localhost/burst".into(),
                max_connections: default_max_connections(),
            },
            storage: StorageConfig::default(),
            websocket: WebSocketConfig::default(),
            telemetry: TelemetryConfig::default(),
            broker: BrokerConfig::default(),
            auth: AuthConfig {
                mode: AuthMode::TrustedHeaders,
                trusted_proxies: vec!["127.0.0.1/32".into()],
                oidc: None,
                ..AuthConfig::default()
            },
            web: WebConfig::default(),
            push: PushConfig::default(),
        }
    }

    #[test]
    fn push_settings_come_from_the_environment() {
        let mut config = base();
        let env: HashMap<&str, &str> = [
            ("BURST_PUSH_ENABLED", "false"),
            ("BURST_PUSH_MESSAGE_TEXT", "false"),
            (
                "BURST_PUSH_ENDPOINT_HOSTS",
                " FCM.googleapis.com, 127.0.0.1 ,,",
            ),
            ("BURST_PUSH_CONTACT", "mailto:ops@example.com"),
        ]
        .into();
        apply_overrides(&mut config, |name| env.get(name).map(|v| v.to_string()))
            .expect("overrides");
        assert!(!config.push.enabled);
        assert!(!config.push.message_text);
        assert_eq!(
            config.push.endpoint_hosts,
            ["fcm.googleapis.com", "127.0.0.1"]
        );
        assert_eq!(
            config.push.contact.as_deref(),
            Some("mailto:ops@example.com")
        );
        config.validate().expect("valid");
    }

    #[test]
    fn push_is_on_by_default_toward_the_browser_vendors() {
        let push = PushConfig::default();
        assert!(push.enabled && push.message_text);
        assert_eq!(
            push.endpoint_hosts,
            [
                "fcm.googleapis.com",
                "push.services.mozilla.com",
                "push.apple.com",
                "notify.windows.com"
            ]
        );
        assert_eq!(push.contact, None);
    }

    #[test]
    fn a_push_contact_is_a_mailto_or_https_uri() {
        for good in ["mailto:ops@example.com", "https://chat.example.com"] {
            let mut config = base();
            config.push.contact = Some(good.into());
            config.validate().unwrap_or_else(|e| panic!("{good}: {e}"));
        }
        for bad in [
            "ops@example.com",
            "http://chat.example.com",
            "mailto:",
            "urn:burst",
        ] {
            let mut config = base();
            config.push.contact = Some(bad.into());
            let err = config.validate().expect_err(bad).to_string();
            assert!(err.contains("push.contact"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_push_endpoint_host_is_a_name_or_an_address() {
        for good in ["push.example.com", "127.0.0.1", "::1"] {
            let mut config = base();
            config.push.endpoint_hosts = vec![good.into()];
            config.validate().unwrap_or_else(|e| panic!("{good}: {e}"));
        }
        for bad in [
            "",
            "https://push.example.com",
            "push.example.com:443",
            "push example",
        ] {
            let mut config = base();
            config.push.endpoint_hosts = vec![bad.into()];
            let err = config.validate().expect_err(bad).to_string();
            assert!(err.contains("push.endpoint_hosts"), "{bad}: {err}");
        }
    }

    #[test]
    fn the_web_client_settings_can_come_from_the_environment() {
        let config = with(&[
            ("BURST_WEB_ROOT", "/srv/burst/web"),
            (
                "BURST_WEB_OIDC_AUTHORITY",
                "https://idp.example/realms/burst",
            ),
            ("BURST_WEB_OIDC_CLIENT_ID", "burst-web"),
            (
                "BURST_WEB_OIDC_REDIRECT_URI",
                "https://chat.example/callback",
            ),
            ("BURST_WEB_OIDC_SCOPE", "openid profile email"),
        ]);
        assert_eq!(config.web.root.as_deref(), Some("/srv/burst/web"));
        assert_eq!(
            config.web.oidc_authority.as_deref(),
            Some("https://idp.example/realms/burst")
        );
        assert_eq!(config.web.oidc_client_id.as_deref(), Some("burst-web"));
        assert_eq!(
            config.web.oidc_redirect_uri.as_deref(),
            Some("https://chat.example/callback")
        );
        assert_eq!(
            config.web.oidc_scope.as_deref(),
            Some("openid profile email")
        );
    }

    #[test]
    fn oidc_is_the_default_mode_and_starts_on_local_accounts_alone() {
        let mut config = base();
        config.auth = AuthConfig::default();
        assert_eq!(config.auth.mode, AuthMode::Oidc);
        assert!(config.auth.local.enabled);
        assert!(config.auth.oidc.is_none());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn oidc_mode_cannot_start_with_neither_an_issuer_nor_local_accounts() {
        let mut config = base();
        config.auth = AuthConfig::default();
        config.auth.local.enabled = false;
        let err = config.validate().expect_err("no way to sign in");
        assert!(
            err.to_string().contains("BURST_AUTH_OIDC_ISSUER_URL"),
            "{err}"
        );
        assert!(err.to_string().contains("trusted-headers"), "{err}");
    }

    #[test]
    fn the_local_account_settings_can_come_from_the_environment() {
        let config = with(&[
            ("BURST_AUTH_LOCAL_ENABLED", "false"),
            ("BURST_AUTH_LOCAL_ISSUER", "https://chat.example"),
            ("BURST_AUTH_LOCAL_ACCESS_TOKEN_TTL_SECS", "300"),
            ("BURST_AUTH_LOCAL_REFRESH_TOKEN_TTL_SECS", "86400"),
            ("BURST_AUTH_LOCAL_MAX_FAILED_LOGINS", "3"),
            ("BURST_AUTH_LOCAL_FAILED_LOGIN_WINDOW_SECS", "60"),
            ("BURST_AUTH_LOCAL_SETUP_TOKEN", "a-setup-token-of-24-chars"),
            ("BURST_AUTH_LOCAL_SECURE_COOKIE", "false"),
            ("BURST_AUTH_LOCAL_OPEN_REGISTRATION", "true"),
        ]);
        let local = &config.auth.local;
        assert!(!local.enabled);
        assert_eq!(local.issuer, "https://chat.example");
        assert_eq!(local.access_token_ttl_secs, 300);
        assert_eq!(local.refresh_token_ttl_secs, 86400);
        assert_eq!(local.max_failed_logins, 3);
        assert_eq!(local.failed_login_window_secs, 60);
        assert_eq!(
            local.setup_token.as_deref(),
            Some("a-setup-token-of-24-chars")
        );
        assert!(!local.secure_cookie);
        assert!(LocalAccountsConfig::default().secure_cookie);
        assert!(local.open_registration);
        assert!(!LocalAccountsConfig::default().open_registration);
        let unset = with(&[("BURST_AUTH_LOCAL_SETUP_TOKEN", "")]);
        assert_eq!(unset.auth.local.setup_token, None, "empty is unset");
    }

    #[test]
    fn a_setup_token_outside_its_length_bounds_is_refused() {
        for (token, valid) in [
            ("x".repeat(15), false),
            ("x".repeat(16), true),
            ("x".repeat(256), true),
            ("x".repeat(257), false),
        ] {
            let mut config = base();
            config.auth.local.setup_token = Some(token.clone());
            match config.validate() {
                Ok(()) => assert!(valid, "{} characters accepted", token.len()),
                Err(err) => {
                    assert!(!valid, "{} characters refused: {err}", token.len());
                    assert!(err.to_string().contains("setup_token"), "{err}");
                }
            }
        }
    }

    #[test]
    fn local_account_limits_of_zero_are_refused() {
        for (name, set) in [
            (
                "access_token_ttl_secs",
                (|l: &mut LocalAccountsConfig| l.access_token_ttl_secs = 0)
                    as fn(&mut LocalAccountsConfig),
            ),
            ("refresh_token_ttl_secs", |l| l.refresh_token_ttl_secs = 0),
            ("failed_login_window_secs", |l| {
                l.failed_login_window_secs = 0
            }),
            ("max_failed_logins", |l| l.max_failed_logins = 0),
        ] {
            let mut config = base();
            set(&mut config.auth.local);
            let err = config.validate().expect_err(name);
            assert!(err.to_string().contains(name), "{err}");
        }
        let mut config = base();
        config.auth.local.issuer = " ".into();
        assert!(config.validate().is_err(), "an empty issuer");
    }

    #[test]
    fn the_local_issuer_is_a_uri() {
        assert_eq!(LocalAccountsConfig::default().issuer, "urn:burst");
        for (issuer, valid) in [
            ("urn:burst", true),
            ("https://chat.example.com", true),
            ("tag:example.com,2026:burst", true),
            ("burst", false),
            ("", false),
            (":burst", false),
            ("1urn:burst", false),
            ("urn:", false),
            ("urn:burst chat", false),
        ] {
            let mut config = base();
            config.auth.local.issuer = issuer.into();
            match config.validate() {
                Ok(()) => assert!(valid, "{issuer:?} accepted"),
                Err(err) => {
                    assert!(!valid, "{issuer:?} refused: {err}");
                    assert!(err.to_string().contains("must be a URI"), "{err}");
                }
            }
        }
    }

    #[test]
    fn the_oidc_settings_can_come_from_the_environment() {
        let config = with(&[
            ("BURST_AUTH_MODE", "oidc"),
            (
                "BURST_AUTH_OIDC_ISSUER_URL",
                "https://idp.example/realms/burst",
            ),
            ("BURST_AUTH_OIDC_AUDIENCE", "burst"),
            (
                "BURST_AUTH_OIDC_ISSUER_OVERRIDE",
                "https://login.example/realms/burst",
            ),
            ("BURST_AUTH_OIDC_GROUPS_CLAIM", "/realm_access/roles"),
            ("BURST_AUTH_OIDC_GROUPS_CLAIM_SEPARATOR", ","),
            ("BURST_AUTH_OIDC_CLOCK_SKEW_SECS", "30"),
            ("BURST_AUTH_OIDC_JWKS_REFRESH_SECS", "600"),
            ("BURST_AUTH_OIDC_HTTP_TIMEOUT_SECS", "3"),
        ]);
        assert_eq!(config.auth.mode, AuthMode::Oidc);
        let oidc = config.auth.oidc.as_ref().expect("an oidc section");
        assert_eq!(oidc.issuer_url, "https://idp.example/realms/burst");
        assert_eq!(oidc.audience.as_deref(), Some("burst"));
        assert_eq!(
            oidc.issuer_override.as_deref(),
            Some("https://login.example/realms/burst")
        );
        assert_eq!(oidc.groups_claim.as_deref(), Some("/realm_access/roles"));
        assert_eq!(oidc.groups_claim_separator.as_deref(), Some(","));
        assert_eq!(oidc.clock_skew_secs, 30);
        assert_eq!(oidc.jwks_refresh_secs, 600);
        assert_eq!(oidc.http_timeout_secs, 3);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn an_empty_optional_oidc_variable_leaves_the_setting_unset() {
        let config = with(&[
            ("BURST_AUTH_OIDC_ISSUER_URL", "https://idp.example"),
            ("BURST_AUTH_OIDC_AUDIENCE", ""),
        ]);
        assert_eq!(config.auth.oidc.expect("an oidc section").audience, None);
    }

    #[test]
    fn an_unknown_auth_mode_is_an_error_naming_the_variable() {
        let mut config = base();
        let err = apply_overrides(&mut config, |name| {
            (name == "BURST_AUTH_MODE").then(|| "gateway".to_string())
        })
        .expect_err("gateway is not a mode");
        assert!(err.to_string().contains("BURST_AUTH_MODE"), "{err}");
    }

    #[test]
    fn an_issuer_reached_over_plain_http_is_refused_unless_it_is_local() {
        let config = with(&[
            ("BURST_AUTH_MODE", "oidc"),
            (
                "BURST_AUTH_OIDC_ISSUER_URL",
                "http://idp.example/realms/burst",
            ),
        ]);
        assert!(matches!(config.validate(), Err(ConfigError::Invalid(_))));

        assert!(is_permitted_idp_url("https://idp.example/realms/burst"));
        assert!(is_permitted_idp_url("http://localhost:9099"));
        assert!(is_permitted_idp_url("http://127.0.0.1:9099/issuer"));
        assert!(is_permitted_idp_url("http://[::1]:9099"));
        assert!(!is_permitted_idp_url("http://10.0.0.5:8080"));
        assert!(!is_permitted_idp_url("ftp://idp.example"));
        assert!(!is_permitted_idp_url("not a url"));
    }

    fn with(vars: &[(&str, &str)]) -> Config {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut config = base();
        apply_overrides(&mut config, |name| vars.get(name).cloned()).expect("valid overrides");
        config
    }

    #[test]
    fn the_broker_is_chosen_from_the_environment() {
        assert_eq!(with(&[]).broker.backend, "in_process");
        assert_eq!(
            with(&[("BURST_BROKER_BACKEND", "pg_notify")])
                .broker
                .backend,
            "pg_notify"
        );
    }

    #[test]
    fn an_unknown_broker_is_refused_rather_than_run_in_process() {
        let config = with(&[("BURST_BROKER_BACKEND", "pg-notify")]);
        assert!(matches!(config.validate(), Err(ConfigError::Invalid(_))));
        assert!(
            with(&[("BURST_BROKER_BACKEND", "pg_notify")])
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn an_export_limit_below_the_file_limit_is_refused() {
        let config = with(&[
            ("BURST_STORAGE_MAX_FILE_SIZE", "2097152"),
            ("BURST_STORAGE_MAX_EXPORT_SIZE", "1048576"),
        ]);
        let err = config
            .validate()
            .expect_err("export limit below file limit");
        assert!(err.to_string().contains("storage.max_export_size"), "{err}");
        assert!(
            with(&[
                ("BURST_STORAGE_MAX_FILE_SIZE", "1048576"),
                ("BURST_STORAGE_MAX_EXPORT_SIZE", "1048576"),
            ])
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn every_documented_setting_can_come_from_the_environment() {
        let config = with(&[
            ("BURST_SERVER_SHUTDOWN_TIMEOUT_SECS", "12"),
            ("BURST_STORAGE_MAX_FILE_SIZE", "1048576"),
            ("BURST_STORAGE_MAX_FILES_PER_MESSAGE", "3"),
            ("BURST_STORAGE_MAX_EXPORT_SIZE", "2097152"),
            ("BURST_STORAGE_MAX_MESSAGE_SIZE", "3145728"),
            ("BURST_STORAGE_CLEANUP_INTERVAL_SECS", "60"),
            ("BURST_STORAGE_CLEANUP_RETENTION_DAYS", "7"),
            ("BURST_WEBSOCKET_BROADCAST_CAPACITY", "2048"),
            ("BURST_WEBSOCKET_EVENT_BUFFER_CAPACITY", "512"),
            ("BURST_WEBSOCKET_SESSION_CHECK_SECS", "10"),
            ("BURST_TELEMETRY_OTLP_ENDPOINT", "http://otel:4317"),
            ("BURST_TELEMETRY_TRACE_SAMPLE_RATE", "0.25"),
        ]);
        assert_eq!(config.server.shutdown_timeout_secs, 12);
        assert_eq!(config.storage.max_file_size, 1_048_576);
        assert_eq!(config.storage.max_files_per_message, 3);
        assert_eq!(config.storage.max_export_size, 2_097_152);
        assert_eq!(config.storage.max_message_size, 3_145_728);
        assert_eq!(config.storage.cleanup_interval_secs, 60);
        assert_eq!(config.storage.cleanup_retention_days, 7);
        assert_eq!(config.websocket.broadcast_capacity, 2048);
        assert_eq!(config.websocket.event_buffer_capacity, 512);
        assert_eq!(config.websocket.session_check_secs, 10);
        assert_eq!(
            config.telemetry.otlp_endpoint.as_deref(),
            Some("http://otel:4317")
        );
        assert!((config.telemetry.trace_sample_rate - 0.25).abs() < f64::EPSILON);
    }

    #[test]
    fn sockets_check_their_credential_at_least_every_second() {
        assert_eq!(with(&[]).websocket.session_check_secs, 30);
        let err = with(&[("BURST_WEBSOCKET_SESSION_CHECK_SECS", "0")])
            .validate()
            .expect_err("no check at all");
        assert!(err.to_string().contains("session_check_secs"), "{err}");
    }

    #[test]
    fn a_message_limit_below_the_file_limit_is_refused() {
        let err = with(&[
            ("BURST_STORAGE_MAX_FILE_SIZE", "2097152"),
            ("BURST_STORAGE_MAX_MESSAGE_SIZE", "1048576"),
        ])
        .validate()
        .expect_err("a message must be able to carry a file of the maximum size");
        assert!(err.to_string().contains("max_message_size"), "{err}");
        assert!(
            with(&[("BURST_STORAGE_MAX_MESSAGE_SIZE", "20971520")])
                .validate()
                .is_ok(),
            "a message limit equal to the file limit is enough"
        );
    }

    #[test]
    fn a_number_that_does_not_parse_is_an_error_naming_the_variable() {
        let mut config = base();
        let err = apply_overrides(&mut config, |name| {
            (name == "BURST_STORAGE_MAX_FILE_SIZE").then(|| "50MB".to_string())
        })
        .expect_err("50MB is not a number of bytes");
        assert!(
            err.to_string().contains("BURST_STORAGE_MAX_FILE_SIZE"),
            "{err}"
        );
    }

    #[test]
    fn the_required_groups_come_from_the_environment() {
        let config = with(&[("BURST_AUTH_REQUIRED_GROUPS", " chat-users, ,chat-admins ")]);
        assert_eq!(
            config.auth.required_groups,
            vec!["chat-users", "chat-admins"]
        );
        assert!(with(&[]).auth.required_groups.is_empty());
    }

    #[test]
    fn the_role_groups_default_to_the_role_names_and_come_from_the_environment() {
        let config = with(&[]);
        assert_eq!(config.auth.admin_groups, vec!["admin"]);
        assert_eq!(config.auth.integrator_groups, vec!["integrator"]);

        let config = with(&[
            ("BURST_AUTH_ADMIN_GROUPS", "chat-admins, ops"),
            ("BURST_AUTH_INTEGRATOR_GROUPS", "chat-bots"),
        ]);
        assert_eq!(config.auth.admin_groups, vec!["chat-admins", "ops"]);
        assert_eq!(config.auth.integrator_groups, vec!["chat-bots"]);
    }

    #[test]
    fn the_required_groups_come_from_the_file() {
        let config: Config = toml::from_str(
            r#"
            [database]
            url = "postgres://localhost/burst"
            [auth]
            required_groups = ["chat-users"]
            "#,
        )
        .expect("config");
        assert_eq!(config.auth.required_groups, vec!["chat-users"]);
    }

    #[test]
    fn the_other_overrides_still_apply() {
        let config = with(&[
            ("BURST_DATABASE_MAX_CONNECTIONS", "7"),
            ("BURST_AUTH_TRUSTED_PROXIES", "10.0.0.0/8, 192.168.0.0/16"),
            ("BURST_STORAGE_BACKEND", "gateway"),
        ]);
        assert_eq!(config.database.max_connections, 7);
        assert_eq!(
            config.auth.trusted_proxies,
            vec!["10.0.0.0/8", "192.168.0.0/16"]
        );
        assert_eq!(config.storage.backend, "gateway");
    }
}
