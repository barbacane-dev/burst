# Docker Compose

> Commands below use `docker`. Podman is a drop-in alternative: `podman compose`
> and `podman build` take the same arguments, and podman reads a `Dockerfile`
> without renaming. The Makefile picks whichever is installed, so `make` targets
> need no change.

The full-stack Docker Compose runs Burst, PostgreSQL, RustFS, and Barbacane in containers with a zero-trust topology.

## Prerequisites

```bash
# Compile the Barbacane gateway artifact (required once, or after spec changes)
make gateway-compile
```

## Starting

```bash
docker compose -f docker/docker-compose.yaml pull
docker compose -f docker/docker-compose.yaml up -d
```

`pull` fetches the images of the release the checkout is at (`ghcr.io/barbacane-dev/burst`, `burst-nginx` and `burst-aio`); to run your own build instead, see [Building from Source](#building-from-source).

This starts four services:

| Service | Role | Exposed |
|---------|------|---------|
| **barbacane** | API gateway (auth, rate limiting, S3 proxy) | `:8080` (public) |
| **burst** | Messaging API server | `:3001` admin only |
| **postgres** | Database | Internal only |
| **rustfs** | S3-compatible object storage | Internal only |

## Zero-Trust Topology

```
Browser → Barbacane (:8080) → Burst (internal :3000)
               ↑                    ↓
          OIDC Provider        Barbacane S3 → RustFS
                                    ↓
                              PostgreSQL
```

- Burst's API port (3000) is **not exposed** to the host. All API traffic goes through Barbacane.
- Burst's admin port (3001) is exposed for health checks and Prometheus metrics scraping.
- PostgreSQL and RustFS are only accessible on the Docker internal network.

## Configuration

The compose uses environment variables. Override defaults by setting them in your shell or a `.env` file:

```bash
# Required for the gateway (set in the compose file by default)
BURST_UPSTREAM_URL=http://burst:3000
BURST_UPSTREAM_WS_URL=ws://burst:3000
BURST_OIDC_ISSUER_URL=http://host.docker.internal:9099/burst
# Upstreams are on the private compose network; Barbacane's plugin SSRF
# guard blocks that egress unless set (set in the compose file by default)
BARBACANE_ALLOW_INTERNAL_EGRESS=true
```

The web client signs in with the identity provider directly. Register it there as a public client with the redirect URI `https://<your host>/callback`, and set its client ID in `docker/.env`:

```bash
OIDC_CLIENT_ID=burst
# Only when the browser signs in at another issuer address than the one tokens
# carry (BURST_OIDC_ISSUER_OVERRIDE, else BURST_OIDC_ISSUER_URL)
OIDC_AUTHORITY=https://id.example.com/realms/burst
```

`OIDC_REDIRECT_URI` and `OIDC_SCOPE` are optional. Compose refuses to start without `OIDC_CLIENT_ID`: without it the web client has no way to sign in. `LOCAL_ACCOUNTS=true` shows the sign-in form for Burst accounts, which works behind the gateway only with Burst as its issuer ([Behind a Gateway](../admin/local-accounts.md#behind-a-gateway)).

See [Environment Variables](../reference/environment-variables.md) for the complete list.

## Memory Footprint

| Container | Memory (idle) |
|-----------|--------------|
| Burst | ~2 MB |
| PostgreSQL | ~21 MB |
| RustFS | ~53 MB |
| Barbacane | ~10 MB |
| **Total** | **~86 MB** |

The full stack runs comfortably on a 512 MB VPS.

## Building from Source

The Burst images copy a binary built beforehand, as the release workflow does, from `bin/<arch>/burst`:

```bash
cargo build --release
mkdir -p bin/amd64 && cp target/release/burst bin/amd64/   # bin/arm64 on ARM
docker compose -f docker/docker-compose.yaml up -d --build
```

`--build` builds every image the compose file names from the checkout; the nginx image builds the web client itself.

## Stopping

```bash
docker compose -f docker/docker-compose.yaml down
```

Add `-v` to also remove data volumes (PostgreSQL data, RustFS objects).
