# Burst

Open-source team messaging built on [Barbacane](https://github.com/barbacane-dev/barbacane).

## Prerequisites

- Rust (stable)
- Node.js 20+
- Docker
- [k6](https://grafana.com/docs/k6/) (for smoke tests)

## Development setup

To run Burst rather than work on it, follow the [Quick Start](docs/guide/quick-start.md): the all-in-one image and PostgreSQL.

```bash
# 1. Start PostgreSQL + mock OIDC server
make services

# 2. Compile the gateway artifact (first time + after spec changes)
make gateway-compile

# 3. Seed the database (first time only)
make seed

# 4. Start the three remaining processes (each in its own terminal)
make gateway    # Barbacane on :8080
make server     # Burst API on :3000
make ui         # Vite on :5173
```

Open http://localhost:5173 and sign in with `alice` (any password).

## OpenAPI linting

The API spec is linted with [vacuum](https://quobix.com/vacuum/) using Burst-specific rules (ADR-005) and the [Barbacane ruleset](https://docs.barbacane.dev/guide/vacuum.html).

```bash
# Download the Barbacane ruleset and the custom functions it references,
# then lint. The function list comes from the ruleset, so it tracks what
# docs.barbacane.dev publishes.
make lint-spec
```

CI runs the same download and lint on each run.

## Architecture

**Development** (Vite proxies API + WS to Barbacane):

```
Browser (:5173) → Vite ─┬─ /api/* → Barbacane (:8080) → Burst (:3000) → PostgreSQL (:5432)
                         ├─ /ws   → Barbacane (:8080) → Burst
                         └─ /*    → SPA (HMR)                    ↓
                                    Mock OIDC (:9099)    Barbacane-S3 (:8081) → RustFS (:9000)
```

**Production — all-in-one** (one container beside PostgreSQL, Burst serving the web client, files on a volume):

```
Browser → Barbacane API (:8080) ─┬─ /api/* → Burst (:3000) → PostgreSQL
                                 ├─ /ws    → Burst (:3000)    files: /var/lib/burst
                                 └─ /*     → Burst (:3000) (web client)
```

With files in S3, the image also runs its storage sidecar: Burst → Barbacane S3 (:8081) → the bucket.

**Production — multi-service** (nginx + separate containers):

```
Browser → nginx (:8080) ─┬─ /*     → SPA static files
                          ├─ /api/* → Barbacane (internal) → Burst → PostgreSQL
                          └─ /ws   → Barbacane (internal) → Burst
                                          ↓
                                   Barbacane S3 (internal) → RustFS
```

Two Barbacane instances wherever files go to S3 (zero-trust, minimal attack surface):

- **Public gateway** — oidc-auth, acl, rate-limit, request-size-limit, response-transformer, http-upstream, ws-upstream. Handles all API, WebSocket, and web client traffic.
- **S3 sidecar** — s3, apikey-auth only. Internal, serves Burst's file storage operations.

Barbacane validates JWTs (oidc-auth plugin) and sets `X-Auth-Consumer` / `X-Auth-Consumer-Groups` before forwarding to Burst. JIT user provisioning maps `preferred_username`, `name`, `email` from OIDC claims, and `admin` group to admin role. WebSocket auth uses `?access_token=` query param (RFC 6750 §2.3).

### Production deployment

**All-in-one** (recommended: two services, the image and PostgreSQL; no gateway compilation needed):

```bash
cp docker/.env.example docker/.env   # Set POSTGRES_PASSWORD
docker compose -f docker/docker-compose.all-in-one.yaml pull
docker compose -f docker/docker-compose.all-in-one.yaml up -d
```

People sign in with Burst accounts: the first admin is created with the setup token Burst logs (`docker compose ... logs burst | grep setup_token`). Setting `BURST_OIDC_ISSUER_URL` and `OIDC_CLIENT_ID` signs them in with your identity provider instead ([Quick Start](docs/guide/quick-start.md)).

Files are kept on the `burstdata` volume. To keep them in S3 instead, add `-f docker/docker-compose.all-in-one.s3.yaml`, which runs RustFS (or point its `BURST_S3_*` settings at your own bucket).

`docker/backup.sh` writes the database and the files volume to one archive, and `docker/restore.sh <archive>` puts them back; [Backup, Restore and Upgrades](docs/guide/backup.md) also covers moving to the next PostgreSQL major version.

**Multi-service** (zero-trust topology with nginx):

```bash
cp docker/.env.example docker/.env   # Configure secrets
make gateway-compile                  # Compile Barbacane artifacts
docker compose -f docker/docker-compose.yaml pull
docker compose -f docker/docker-compose.yaml up -d
```

## Make targets

Run `make help` for the full list. Key targets:

| Target | Description |
|--------|-------------|
| `make services` | PostgreSQL + mock OIDC + RustFS (Docker) |
| `make gateway-compile` | Compile both Barbacane artifacts (API + S3 sidecar) |
| `make gateway` | Run Barbacane gateway |
| `make server` | Run Burst API server |
| `make ui` | Run Vite dev server |
| `make seed` | Seed database with test users |
| `make db` | Open psql shell |
| `make all` | Compile gateway + start everything (overmind, or hivemind if that is what you have) |
| `make stop` | Stop the process set and free its ports |
| `make restart` | Recompile gateway and restart everything |
| `make check` | Format, lint, and test |
| `make smoke` | Run k6 smoke tests (170 checks) |
| `make smoke-s3` | Run S3 storage smoke test (Burst → Barbacane → RustFS) |
| `make e2e` | Run Playwright E2E tests (requires stack running) |

## Test users

| Username | Role | Password |
|----------|------|----------|
| `alice` | admin | anything |
| `bob` | member | anything |

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the development workflow, and the [`good first issue`](https://github.com/barbacane-dev/burst/labels/good%20first%20issue) label for a place to start. Questions and ideas go in [Discussions](https://github.com/barbacane-dev/burst/discussions).

## License

Burst is licensed under the [Apache License 2.0](LICENSE).
