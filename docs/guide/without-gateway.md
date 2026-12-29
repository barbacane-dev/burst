# Burst Without the Gateway

Burst runs on its own for development and on trusted networks only. It then validates the identity provider's tokens itself ([ADR-014](https://github.com/barbacane-dev/burst/blob/main/adr/014-gateway-optional-deployment.md)), but nothing applies what the gateway does in every other install: rate limits, request validation against the API description, request size limits and the security headers. An install reachable from networks you do not trust uses the [all-in-one install](quick-start.md) or the [installs for several nodes](multi-node.md) ([ADR-018](https://github.com/barbacane-dev/burst/blob/main/adr/018-all-in-one-default-install.md)).

## Requirements

- **PostgreSQL 16+** (17 recommended)
- An **OIDC provider** (Keycloak, Auth0, Okta, etc.)

## Running the Binary

```bash
# 1. Download the binary (from GitHub Releases)
curl -fSL -o burst https://github.com/barbacane-dev/burst/releases/latest/download/burst-linux-amd64
chmod +x burst

# 2. Create config file
cat > burst.toml <<'TOML'
[server]
listen = "0.0.0.0:3000"
admin_listen = "127.0.0.1:3001"

[database]
url = "postgres://burst:secretpass@db.example.com:5432/burst"
max_connections = 20

[auth.oidc]
issuer_url = "https://id.example.com/realms/burst"
audience = "burst"
groups_claim = "roles"

[web]
oidc_authority = "https://id.example.com/realms/burst"
oidc_client_id = "burst"
TOML

# 3. Run (migrations applied automatically on startup)
./burst burst.toml
```

Burst serves the web client and the API on port 3000. [OIDC & SSO](../admin/oidc.md#standalone-configuration) lists the `[auth.oidc]` settings.

## Verify

```bash
# Health check (admin port)
curl http://localhost:3001/health/ready
# Prometheus metrics
curl http://localhost:3001/metrics
```

## Startup Sequence

These steps, and the shutdown below, are the same in every install.

1. Load configuration (TOML + env var overrides)
2. Connect to PostgreSQL (fails fast if unreachable)
3. Run embedded migrations automatically
4. Initialize storage backend, broker, metrics
5. Start listening on API port (3000) and admin port (3001)

## Graceful Shutdown

On `SIGTERM` or `SIGINT`:

1. Stop accepting new connections
2. Send WebSocket Close(1001) frames to connected clients
3. Wait for in-flight requests (configurable timeout, default 30s)
4. Close database connection pool
5. Flush OpenTelemetry spans
6. Exit with code 0
