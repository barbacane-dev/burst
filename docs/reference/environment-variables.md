## Environment Variables

Every Burst configuration option can be set via an environment variable.
Environment variables take precedence over values in `burst.toml`.

Variables fall into two categories: **Burst server** variables (consumed by the
Burst binary) and **Barbacane gateway** variables (consumed by the Barbacane
processes via `env://` references in the OpenAPI spec).

## Burst Server Variables

These variables configure the Burst server itself. Each one maps directly to a
key in `burst.toml` (see [Configuration Reference](./configuration.md)).

| Variable | Config equivalent | Default | Description |
|----------|------------------|---------|-------------|
| `BURST_DATABASE_URL` | `database.url` | *required* | PostgreSQL connection string |
| `BURST_DATABASE_MAX_CONNECTIONS` | `database.max_connections` | `20` | Maximum pool connections |
| `BURST_SERVER_LISTEN` | `server.listen` | `0.0.0.0:3000` | Main server listen address |
| `BURST_SERVER_ADMIN_LISTEN` | `server.admin_listen` | `0.0.0.0:3001` | Admin server listen address |
| `BURST_SERVER_SHUTDOWN_TIMEOUT_SECS` | `server.shutdown_timeout_secs` | `30` | Graceful shutdown timeout |
| `BURST_AUTH_MODE` | `auth.mode` | `oidc` | `oidc` or `trusted-headers`; the all-in-one image sets `trusted-headers`, trusting its own gateway on the loopback |
| `BURST_AUTH_TRUSTED_PROXIES` | `auth.trusted_proxies` | *none* | Comma-separated addresses or CIDR ranges; required in `trusted-headers` mode |
| `BURST_AUTH_ADMIN_GROUPS` | `auth.admin_groups` | `admin` | Comma-separated groups that give the `admin` role |
| `BURST_AUTH_INTEGRATOR_GROUPS` | `auth.integrator_groups` | `integrator` | Comma-separated groups that give the `integrator` role |
| `BURST_AUTH_REQUIRED_GROUPS` | `auth.required_groups` | *none* | Comma-separated groups an identity from the identity provider must hold one of to use Burst |
| `BURST_AUTH_OIDC_ISSUER_URL` | `auth.oidc.issuer_url` | *none* | OIDC issuer; required in `oidc` mode when local accounts are disabled |
| `BURST_AUTH_OIDC_AUDIENCE` | `auth.oidc.audience` | *none* | Required `aud` claim |
| `BURST_AUTH_OIDC_GROUPS_CLAIM` | `auth.oidc.groups_claim` | *none* | Groups claim name or JSON Pointer |
| `BURST_AUTH_OIDC_GROUPS_CLAIM_SEPARATOR` | `auth.oidc.groups_claim_separator` | *none* | Separator for a string groups claim |
| `BURST_AUTH_OIDC_ISSUER_OVERRIDE` | `auth.oidc.issuer_override` | *none* | Expected `iss`, if not the discovered issuer |
| `BURST_AUTH_OIDC_CLOCK_SKEW_SECS` | `auth.oidc.clock_skew_secs` | `60` | Tolerance for `exp` and `nbf` |
| `BURST_AUTH_OIDC_JWKS_REFRESH_SECS` | `auth.oidc.jwks_refresh_secs` | `300` | Key set lifetime before a refetch |
| `BURST_AUTH_OIDC_HTTP_TIMEOUT_SECS` | `auth.oidc.http_timeout_secs` | `5` | Discovery and key set request timeout |
| `BURST_AUTH_LOCAL_ENABLED` | `auth.local.enabled` | `true` | Sign-in with Burst accounts at `/api/auth/*` |
| `BURST_AUTH_LOCAL_ISSUER` | `auth.local.issuer` | `urn:burst` | `iss` claim of the access tokens Burst signs, a URI |
| `BURST_AUTH_LOCAL_ACCESS_TOKEN_TTL_SECS` | `auth.local.access_token_ttl_secs` | `900` | Access token lifetime |
| `BURST_AUTH_LOCAL_REFRESH_TOKEN_TTL_SECS` | `auth.local.refresh_token_ttl_secs` | `604800` | How long a session lasts without a refresh |
| `BURST_AUTH_LOCAL_MAX_FAILED_LOGINS` | `auth.local.max_failed_logins` | `5` | Failed sign-ins per account before it is refused for the window |
| `BURST_AUTH_LOCAL_FAILED_LOGIN_WINDOW_SECS` | `auth.local.failed_login_window_secs` | `900` | Window failed sign-ins are counted in |
| `BURST_AUTH_LOCAL_OPEN_REGISTRATION` | `auth.local.open_registration` | `false` | Registration without an invitation, as a member |
| `BURST_AUTH_LOCAL_SECURE_COOKIE` | `auth.local.secure_cookie` | `true` | Whether the refresh token cookie is `Secure`, named `__Host-burst_refresh`; `false` names it `burst_refresh` |
| `BURST_AUTH_LOCAL_SETUP_TOKEN` | `auth.local.setup_token` | generated at start | Token the first-admin bootstrap asks for; empty means unset |
| `BURST_STORAGE_BACKEND` | `storage.backend` | `local` | Storage backend: `local` or `gateway` |
| `BURST_STORAGE_LOCAL_PATH` | `storage.local_path` | `./uploads` | Local storage directory |
| `BURST_STORAGE_GATEWAY_URL` | `storage.gateway_url` | *none* | S3 sidecar URL |
| `BURST_STORAGE_GATEWAY_API_KEY` | `storage.gateway_api_key` | *none* | S3 sidecar API key |
| `BURST_STORAGE_MAX_FILE_SIZE` | `storage.max_file_size` | `20971520` | Max upload size, in bytes |
| `BURST_STORAGE_MAX_FILES_PER_MESSAGE` | `storage.max_files_per_message` | `10` | Max files per message |
| `BURST_STORAGE_MAX_EXPORT_SIZE` | `storage.max_export_size` | `104857600` | Largest export archive, in bytes; the compose files and the all-in-one image give it to the gateways too |
| `BURST_STORAGE_MAX_MESSAGE_SIZE` | `storage.max_message_size` | `26214400` | Largest message, files and text together, in bytes; the all-in-one image's gateway and the compose files follow it |
| `BURST_STORAGE_CLEANUP_INTERVAL_SECS` | `storage.cleanup_interval_secs` | `3600` | Cleanup task interval |
| `BURST_STORAGE_CLEANUP_RETENTION_DAYS` | `storage.cleanup_retention_days` | `30` | Soft-delete retention |
| `BURST_WEBSOCKET_BROADCAST_CAPACITY` | `websocket.broadcast_capacity` | `1024` | Broadcast channel capacity |
| `BURST_WEBSOCKET_EVENT_BUFFER_CAPACITY` | `websocket.event_buffer_capacity` | `500` | Per-connection event buffer |
| `BURST_WEBSOCKET_SESSION_CHECK_SECS` | `websocket.session_check_secs` | `30` | How often an open WebSocket checks its credential still holds |
| `BURST_PUSH_ENABLED` | `push.enabled` | `true` | Whether Burst offers push subscriptions and sends pushes |
| `BURST_PUSH_MESSAGE_TEXT` | `push.message_text` | `true` | Whether a push carries the message text |
| `BURST_PUSH_ENDPOINT_HOSTS` | `push.endpoint_hosts` | the browsers' push services | Comma-separated hosts Burst sends pushes to |
| `BURST_PUSH_CONTACT` | `push.contact` | *none* | `mailto:` or `https:` contact for push services; empty means unset |
| `BURST_TELEMETRY_OTLP_ENDPOINT` | `telemetry.otlp_endpoint` | *none* | OTLP gRPC endpoint |
| `BURST_TELEMETRY_TRACE_SAMPLE_RATE` | `telemetry.trace_sample_rate` | `1.0` | Trace sampling rate |
| `BURST_BROKER_BACKEND` | `broker.backend` | `in_process` | Broker: `in_process` or `pg_notify` |
| `BURST_WEB_ROOT` | `web.root` | *none* | Directory of a built web client, served instead of the compiled-in one |
| `BURST_WEB_OIDC_AUTHORITY` | `web.oidc_authority` | *none* | Identity provider the web client signs in with |
| `BURST_WEB_OIDC_CLIENT_ID` | `web.oidc_client_id` | *none* | The web client's ID at the identity provider |
| `BURST_WEB_OIDC_REDIRECT_URI` | `web.oidc_redirect_uri` | *none* | Where the identity provider sends the user back |
| `BURST_WEB_OIDC_SCOPE` | `web.oidc_scope` | *none* | Scopes the web client requests |

## Barbacane Gateway Variables

These variables are referenced by `env://` placeholders in the OpenAPI specs
(`specs/burst-api.yaml` and `specs/burst-s3.yaml`). They are read by the
Barbacane gateway processes, not by Burst itself.

### Gateway Process Variables

Read by the Barbacane binary itself, not through `env://` references. Apply to both gateway processes.

| Variable | Description |
|----------|-------------|
| `BARBACANE_ALLOW_INTERNAL_EGRESS` | Set to `true`. Disables Barbacane's plugin SSRF guard, which otherwise blocks egress to loopback, private-network and link-local addresses. Every Burst upstream (the Burst API, the S3 sidecar, RustFS, and an IdP on the same network) is such an address, so without it `oidc-auth` cannot fetch discovery/JWKS and every authenticated request is rejected with 401 |

### Public Gateway Variables

Used by the public Barbacane gateway (port 8080).

| Variable | Description |
|----------|-------------|
| `BURST_UPSTREAM_URL` | HTTP URL of the Burst server (e.g., `http://127.0.0.1:3000`) |
| `BURST_UPSTREAM_WS_URL` | WebSocket URL of the Burst server (e.g., `ws://127.0.0.1:3000`) |
| `BURST_OIDC_ISSUER_URL` | OIDC issuer URL for token validation (e.g., `https://auth.example.com/realms/burst`) |
| `BURST_OIDC_ISSUER_OVERRIDE` | Optional internal OIDC issuer URL when the gateway reaches the IdP via a different address |
| `BURST_OIDC_GROUPS_CLAIM` | JWT claim containing user groups/roles. Defaults to `roles`. Set to `groups` for Authelia, or whatever claim your IdP uses |

With Burst as the issuer of the gateway's tokens, see [Behind a Gateway](../admin/local-accounts.md#behind-a-gateway) for these three.

### All-in-One Image Variables

Read by the all-in-one image's entrypoint.

| Variable | Description |
|----------|-------------|
| `BURST_TLS_CERT` | Certificate chain, PEM, the public gateway serves HTTPS with. Defaults to `/etc/burst/tls/tls.crt`. When this variable or `BURST_TLS_KEY` is set, or either default file exists, port 8080 serves HTTPS and both files must be readable ([HTTPS](../guide/https.md)) |
| `BURST_TLS_KEY` | The certificate's private key, PEM. Defaults to `/etc/burst/tls/tls.key` |
| `BURST_OIDC_ISSUER_URL` | Unset, people sign in with Burst accounts and the gateway verifies the tokens Burst signs. Set, they sign in with that identity provider only: the image turns Burst accounts off and needs `BURST_WEB_OIDC_CLIENT_ID` (`OIDC_CLIENT_ID` in the compose file) |

### S3 Sidecar Variables

Used by the S3 Barbacane sidecar (port 8081).

| Variable | Description |
|----------|-------------|
| `BURST_S3_REGION` | S3 region (e.g., `us-east-1`) |
| `BURST_S3_BUCKET` | S3 bucket name (e.g., `burst-files`) |
| `BURST_S3_ACCESS_KEY_ID` | S3 access key ID |
| `BURST_S3_SECRET_ACCESS_KEY` | S3 secret access key |
| `BURST_S3_ENDPOINT` | S3-compatible endpoint URL (e.g., `http://127.0.0.1:9000` for RustFS/MinIO) |
| `BURST_S3_API_KEY` | API key that authenticates Burst to the sidecar (must match `BURST_STORAGE_GATEWAY_API_KEY`) |

## Shared Secrets

Two variables must match between Burst and the S3 sidecar:

| Burst variable | Sidecar variable | Purpose |
|----------------|------------------|---------|
| `BURST_STORAGE_GATEWAY_API_KEY` | `BURST_S3_API_KEY` | Authenticates Burst to the S3 sidecar |

If these values do not match, file uploads and downloads will fail with
HTTP 403 errors.

## .env.example

Here is a complete `.env.example` you can copy and adapt:

```bash
# ── Burst Server ──────────────────────────────────────────────
BURST_DATABASE_URL=postgres://burst:password@localhost:5432/burst
BURST_SERVER_LISTEN=127.0.0.1:3000
BURST_SERVER_ADMIN_LISTEN=127.0.0.1:3001
BURST_STORAGE_BACKEND=local
BURST_STORAGE_LOCAL_PATH=./uploads
# BURST_STORAGE_BACKEND=gateway
# BURST_STORAGE_GATEWAY_URL=http://127.0.0.1:8081
# BURST_STORAGE_GATEWAY_API_KEY=change-me
# BURST_BROKER_BACKEND=pg_notify

# ── Both Barbacane processes ─────────────────────────────────
BARBACANE_ALLOW_INTERNAL_EGRESS=true

# ── Public Gateway (Barbacane :8080) ─────────────────────────
BURST_UPSTREAM_URL=http://127.0.0.1:3000
BURST_UPSTREAM_WS_URL=ws://127.0.0.1:3000
BURST_OIDC_ISSUER_URL=https://auth.example.com/realms/burst
# BURST_OIDC_ISSUER_OVERRIDE=http://keycloak:8080/realms/burst
BURST_OIDC_GROUPS_CLAIM=roles

# ── S3 Sidecar (Barbacane :8081) ─────────────────────────────
BURST_S3_REGION=us-east-1
BURST_S3_BUCKET=burst-files
BURST_S3_ACCESS_KEY_ID=minioadmin
BURST_S3_SECRET_ACCESS_KEY=minioadmin
BURST_S3_ENDPOINT=http://127.0.0.1:9000
BURST_S3_API_KEY=change-me
```

## Precedence

When the same setting is defined in multiple places, the following precedence
applies (highest to lowest):

1. **Environment variable** — always wins.
2. **Config file** (`burst.toml`) — used when no env var is set.
3. **Default value** — used when neither env var nor config file defines the key.
