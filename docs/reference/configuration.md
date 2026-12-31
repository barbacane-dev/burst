## Configuration Reference

Burst reads its configuration from a TOML file. By default it looks for
`burst.toml` in the working directory. You can override the path with:

```bash
burst --config /path/to/burst.toml
```

Every TOML key can also be set via an environment variable. Environment variables
take precedence over the config file. See
[Environment Variables](./environment-variables.md) for the full mapping.

## [server]

Controls the HTTP server that handles API requests and WebSocket connections.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `listen` | string | `"0.0.0.0:3000"` | Address and port for the main server |
| `admin_listen` | string | `"0.0.0.0:3001"` | Address and port for the admin server (health, metrics) |
| `shutdown_timeout_secs` | integer | `30` | Seconds to wait for in-flight requests during graceful shutdown |

Example:

```toml
[server]
listen = "0.0.0.0:3000"
admin_listen = "0.0.0.0:3001"
shutdown_timeout_secs = 15
```

The admin port exposes `/health` and `/metrics` (Prometheus format). It should
not be exposed to end users.

## [database]

Configures the PostgreSQL connection pool.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `url` | string | *required* | PostgreSQL connection string |
| `max_connections` | integer | `20` | Maximum number of connections in the pool |

Example:

```toml
[database]
url = "postgres://burst:password@localhost:5432/burst"
max_connections = 20
```

Burst runs migrations automatically on startup. You do not need to run a
separate migration step.

## [auth]

How Burst establishes the caller's identity ([ADR-014](../../adr/014-gateway-optional-deployment.md)).

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `mode` | string | `"oidc"` | `"oidc"`: Burst verifies bearer tokens itself. `"trusted-headers"`: a gateway authenticates and forwards the identity in `X-Auth-*` headers |
| `trusted_proxies` | array | `[]` | Addresses or CIDR ranges whose `X-Auth-*` headers are believed. Required in `trusted-headers` mode; Burst refuses to start without it |
| `admin_groups` | array | `["admin"]` | Groups that give an identity from the identity provider the `admin` role ([Role Mapping](../admin/oidc.md#role-mapping)) |
| `integrator_groups` | array | `["integrator"]` | Groups that give such an identity the `integrator` role, unless it is an admin |
| `required_groups` | array | `[]` | Groups an identity from the identity provider must hold one of, by exact name, to use Burst; others are refused with `403` before any account is created ([Required Groups](../admin/oidc.md#required-groups)). Empty admits everyone the provider signs in. Burst accounts and API keys are not checked |

In `oidc` mode the `X-Auth-*` headers are ignored. Requests carry the token in
`Authorization: Bearer`. Three routes a browser opens without headers also
take it as `?access_token=`: the WebSocket upgrade, custom emoji images and
attachment downloads, the same operations that allow it at the gateway.

### [auth.oidc]

The identity provider. Required in `oidc` mode when local accounts are
disabled. Each key means what the same setting of Barbacane's
`oidc-auth` plugin means, so the standalone and gateway tiers accept the same
tokens and derive the same user and groups from them.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `issuer_url` | string | *required* | Where `.well-known/openid-configuration` is served. `https`, or `http` to a loopback address |
| `audience` | string | *none* | Required in the token's `aud` claim. Unset, any audience is accepted, and Burst warns at startup |
| `groups_claim` | string | *none* | Claim holding the caller's groups: a name (`roles`) or a JSON Pointer (`/realm_access/roles`). Unset, the groups are the words of the `scope` claim |
| `groups_claim_separator` | string | *none* | Splits a string-valued groups claim. Unset, such a claim is one group |
| `issuer_override` | string | *none* | The `iss` expected when it differs from the issuer the discovery document names |
| `clock_skew_secs` | integer | `60` | Tolerance for `exp` and `nbf` |
| `jwks_refresh_secs` | integer | `300` | How long a fetched key set is used before it is fetched again. A token naming an unknown key also triggers a fetch, at most once every 10 seconds |
| `http_timeout_secs` | integer | `5` | Timeout for the discovery and key set requests |

Tokens are accepted when signed with RS256, RS384, RS512, ES256 or ES384 by a
key from the issuer's key set, unexpired, and carrying the expected `iss`, `sub`
and (when set) `aud`. The user is `sub`; groups map to the `admin` and
`integrator` roles as described in [OIDC & SSO](../admin/oidc.md#role-mapping).

Example, standalone:

```toml
[auth]
mode = "oidc"

[auth.oidc]
issuer_url = "https://idp.example/realms/burst"
audience = "burst"
groups_claim = "roles"
```

Example, behind Barbacane:

```toml
[auth]
mode = "trusted-headers"
trusted_proxies = ["10.0.0.0/8"]
```

### [auth.local]

Sign-in with a Burst username, or email address, and password
([ADR-015](https://github.com/barbacane-dev/burst/blob/main/adr/015-local-accounts.md)). Enabled by default: in `oidc`
mode with no `[auth.oidc]` section, Burst's own accounts are the only way to
sign in.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `enabled` | boolean | `true` | Serves `/api/auth/login`, `/api/auth/refresh` and `/api/auth/logout`, and accepts the access tokens Burst signs |
| `issuer` | string | `"urn:burst"` | The `iss` claim of those tokens, and the issuer Burst's discovery document names. A URI, as the gateway's `oidc-auth` requires |
| `access_token_ttl_secs` | integer | `900` | Access token lifetime |
| `refresh_token_ttl_secs` | integer | `604800` | A session ends when its refresh token goes this long unused |
| `max_failed_logins` | integer | `5` | Failed sign-ins to one account within the window, by username or email address, before further attempts answer `429` until the window ends. A device that signed in to the account before counts apart |
| `failed_login_window_secs` | integer | `900` | The window failed sign-ins are counted in |
| `open_registration` | boolean | `false` | Lets anyone who reaches the instance create a member account without an invitation |
| `secure_cookie` | boolean | `true` | Hands the refresh token out as the `Secure` cookie `__Host-burst_refresh`, which browsers send over HTTPS only (Chrome and Firefox also to `http://localhost`). `false` for an instance served over plain HTTP: the cookie is then `burst_refresh`, on `/api/auth` |
| `setup_token` | string | none | The token the first-admin bootstrap asks for, 16 to 256 characters. When absent, Burst generates one at each start and logs it while the instance has no user. Instances sharing a database need it set, since each generates its own |

Passwords are stored as Argon2id hashes and need at least 12 characters. A
sign-in returns an access token and a refresh token. The access token is an
ES256 JWT with `iss`, `aud` (`burst`), `sub` (the user ID), `sid` (the
session), `groups` (the user's role), `iat` and `exp`. Each refresh replaces
the refresh token; a replaced one presented again within a minute gets the
same new one, and later ends the session. Signing out, or
deactivating the user, makes the session's access tokens stop working at once,
and closes its open WebSockets within `websocket.session_check_secs`.

The signing key is generated on first start and stored in the database. Its
public half is served at `/.well-known/jwks.json`, and the discovery document
at `/.well-known/openid-configuration` points there, so a gateway's
`oidc-auth` can verify Burst's tokens with Burst as the issuer: see
[Behind a Gateway](../admin/local-accounts.md#behind-a-gateway).

Failed sign-ins are counted per username in each Burst process, whether or
not an account has that username. Behind Barbacane, the gateway also limits
sign-in attempts to 20 a minute per client address.

## [storage]

Controls file storage for attachments.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `backend` | string | `"local"` | Storage backend: `"local"` or `"gateway"` |
| `local_path` | string | `"./uploads"` | Directory for local file storage (only when `backend = "local"`) |
| `gateway_url` | string | *none* | URL of the Barbacane S3 sidecar (only when `backend = "gateway"`) |
| `gateway_api_key` | string | *none* | API key to authenticate with the S3 sidecar |
| `max_file_size` | integer | `20971520` | Maximum size per uploaded file, in bytes. Burst stops reading a larger file and answers `413` |
| `max_files_per_message` | integer | `10` | Maximum number of files attached to a single message |
| `max_export_size` | integer | `104857600` | Largest [data export](../admin/data-export.md) archive, in bytes; at least `max_file_size`. An export that would pass it fails. Behind the gateway, the gateway relays responses up to this size |
| `max_message_size` | integer | `26214400` | Largest message, its files and text together, in bytes; at least `max_file_size`. Burst stops reading a larger one and answers `413`. The gateway's `--max-body-size` must be at least this: the images and the Helm chart set it from this value |
| `blocked_extensions` | array | `["exe", "bat", "sh", "msi", "cmd", "ps1"]` | File extensions rejected on upload |
| `cleanup_interval_secs` | integer | `3600` | How often the background cleanup task runs (seconds) |
| `cleanup_retention_days` | integer | `30` | Days to keep soft-deleted files before permanent removal |

### Local storage

```toml
[storage]
backend = "local"
local_path = "/var/lib/burst/uploads"
max_file_size = 104857600
max_message_size = 125829120
```

### S3 via Barbacane sidecar

```toml
[storage]
backend = "gateway"
gateway_url = "http://127.0.0.1:8081"
gateway_api_key = "a-long-random-secret"
max_file_size = 104857600
max_message_size = 125829120
```

When using the `gateway` backend, `local_path` is ignored. The `gateway_url`
must point to the S3 sidecar, not the public gateway. See
[S3 Storage](../guide/s3-storage.md) for the full setup.

## [websocket]

Tunes WebSocket event broadcasting.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `broadcast_capacity` | integer | `1024` | Channel capacity for broadcasting events to connected clients |
| `event_buffer_capacity` | integer | `500` | Per-connection buffer for outgoing events |
| `session_check_secs` | integer | `30` | How often an open WebSocket checks that its credential still holds: the user is not deactivated, the Burst session is live, the API key is not revoked. A socket that fails the check is closed with code `1008` |

Example:

```toml
[websocket]
broadcast_capacity = 2048
event_buffer_capacity = 512
```

Increase `broadcast_capacity` if you see dropped events under high load.
The `event_buffer_capacity` controls how many events queue per WebSocket
connection before back-pressure kicks in.

## [telemetry]

Configures OpenTelemetry tracing.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `otlp_endpoint` | string | *none* | OTLP gRPC endpoint for trace export (e.g., `http://localhost:4317`) |
| `trace_sample_rate` | float | `1.0` | Sampling rate from `0.0` (no traces) to `1.0` (all traces) |

Example:

```toml
[telemetry]
otlp_endpoint = "http://jaeger:4317"
trace_sample_rate = 0.1
```

When `otlp_endpoint` is not set, tracing is disabled and no spans are exported.
Burst creates child spans under Barbacane's root span when requests arrive
through the gateway.

## [broker]

Configures the event broker for multi-node deployments.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `backend` | string | `"in_process"` | Broker backend: `"in_process"` or `"pg_notify"` |

Example:

```toml
[broker]
backend = "pg_notify"
```

- `"local"` — in-process broadcasting only. Suitable for single-node deployments.
- `"pg_notify"` — uses PostgreSQL `LISTEN/NOTIFY` to propagate events across
  nodes. Requires all nodes to share the same database. See
  [Multi-Node Deployment](../guide/multi-node.md) for details.

## [web]

The web client Burst serves on its main port, and the settings it hands the
client. Release builds carry the client compiled in; a build without one
serves the API alone and logs so at startup.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `root` | string | *none* | A directory holding a built client (`ui/dist`), served instead of the compiled-in one. Burst refuses to start if it has no `index.html` |
| `oidc_authority` | string | *none* | The identity provider the client signs users in with |
| `oidc_client_id` | string | *none* | The client's ID at the identity provider |
| `oidc_redirect_uri` | string | *none* | Where the identity provider sends the user back |
| `oidc_scope` | string | *none* | Scopes the client requests |

`/env.js` also tells the client whether to offer sign-in with a Burst
account, from [`auth.local.enabled`](#authlocal).

Every path outside `/api`, `/ws` and `/env.js` is the client: a file it
contains, or `index.html` for a client-side route such as `/settings`. A
missing path with a file extension, or under `/assets/`, is a 404. Files under
`/assets/` are named by content hash and cached as immutable; everything else,
`/env.js` included, is revalidated on each load.

`/env.js` sets `window.__BURST_ENV__` from these settings when the client
loads, so changing them needs a restart, not a rebuild.

Example:

```toml
[web]
oidc_authority = "https://idp.example/realms/burst"
oidc_client_id = "burst-web"
oidc_redirect_uri = "https://chat.example/callback"
oidc_scope = "openid profile email"
```

## [push]

Web push to the browsers members subscribe from Settings, so notifications
reach them with no Burst window open ([ADR-019](https://github.com/barbacane-dev/burst/blob/main/adr/019-installable-app-and-web-push.md)).
Burst sends a push to a member's browsers when it would notify them and no
client of theirs is in use, following their per-channel preferences and do
not disturb.

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `enabled` | boolean | `true` | Whether Burst offers push subscriptions and sends pushes. Off, the push routes answer 404 and the client hides the setting |
| `message_text` | boolean | `true` | Whether a push carries the message text. `false` sends the author and the channel with "sent a message" or "mentioned you" |
| `endpoint_hosts` | list of strings | the four below | The hosts Burst sends pushes to, each matching itself and its subdomains. HTTPS only, except to a loopback address listed here |
| `contact` | string | *none* | The contact push services see in each push (RFC 8292 `sub`), a `mailto:` or `https:` URI. Unset, it is the address the browser subscribed from |

The default hosts are the push services of the browsers:

| Host | Browsers |
|------|----------|
| `fcm.googleapis.com` | Chrome, and the browsers built on it (Brave, Opera, Samsung Internet) |
| `push.services.mozilla.com` | Firefox |
| `push.apple.com` | Safari on macOS, iOS and iPadOS |
| `notify.windows.com` | Edge |

Burst makes these requests itself, outbound over HTTPS: an install whose
network blocks them gets no push. The browser chooses its push service, so a
member's endpoint is checked against this list when they subscribe and again
before each push, and Burst follows no redirect: no member can make Burst post
to a host of its own network.

The key Burst signs pushes with (VAPID) is generated at the first start and
kept in the database, so every node uses it and subscriptions outlive
restarts. Each payload is encrypted for the subscribing browser (RFC 8291):
the push service cannot read it. `message_text = false` leaves the text out
anyway, for teams whose policy keeps message content on the instance and off
lock screens.

Example:

```toml
[push]
message_text = false
contact = "mailto:ops@example.com"
```

## Full Example

A production-ready configuration with S3 storage and PG NOTIFY:

```toml
[server]
listen = "0.0.0.0:3000"
admin_listen = "0.0.0.0:3001"
shutdown_timeout_secs = 30

[database]
url = "postgres://burst:password@db.internal:5432/burst"
max_connections = 15

[storage]
backend = "gateway"
gateway_url = "http://127.0.0.1:8081"
gateway_api_key = "a-long-random-secret"
max_file_size = 104857600
max_message_size = 125829120
max_files_per_message = 10
blocked_extensions = ["exe", "bat", "cmd", "scr", "ps1", "msi"]
cleanup_interval_secs = 3600
cleanup_retention_days = 30

[websocket]
broadcast_capacity = 2048
event_buffer_capacity = 512

[telemetry]
otlp_endpoint = "http://jaeger:4317"
trace_sample_rate = 0.1

[broker]
backend = "pg_notify"
```

## Minimal Example

The only required setting is the database URL. Everything else has sensible
defaults for single-node local development:

```toml
[database]
url = "postgres://burst:password@localhost:5432/burst"
```
