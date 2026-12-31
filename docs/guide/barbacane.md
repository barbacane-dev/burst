## Barbacane Gateway Integration

Burst uses [Barbacane](https://github.com/barbacane-dev/barbacane) as its API gateway.
Barbacane is a spec-driven gateway: your OpenAPI spec **is** the gateway configuration.
There is no separate routing file — dispatch targets, authentication and rate limiting
all live inside `specs/burst-api.yaml`.

## Two Gateway Instances

A typical Burst deployment runs **two** Barbacane instances, each with a distinct role.

### Public gateway (port 8080)

Handles all client-facing traffic — REST API calls and WebSocket connections.

| Plugin | Purpose |
|--------|---------|
| `oidc-auth` | Validates JWT tokens from your identity provider |
| `rate-limit` | Throttles requests per consumer |
| `response-transformer` | Sets `Referrer-Policy`, `Permissions-Policy` and `Content-Security-Policy` on every response that has none |
| `request-size-limit` | Holds every request body to 1 MiB, except a message's |
| `http-upstream` | Proxies REST requests to the Burst server |
| `ws-upstream` | Proxies WebSocket connections to the Burst server |

Every response to a request that matches an operation carries
`X-Frame-Options: DENY` and `X-Content-Type-Options: nosniff`, which Barbacane
sets, plus `Referrer-Policy: strict-origin-when-cross-origin`,
`Permissions-Policy: camera=(), microphone=(), geolocation=()` and a
`Content-Security-Policy` from `response-transformer`, first in the global
chain so that a `401` or a `429` carries them too. A request that matches no
operation gets the first two.

The Content-Security-Policy lets the web client run only its own scripts: no
inline script or event handler, no plugin, no framing by another site. It
allows connections and images over HTTPS, since the client fetches from the
identity provider and shows the avatars it provides. Profile pictures and file
previews keep the stricter policy Burst sets on them: `response-transformer`
adds a header only where the response has none. In the installs for several
nodes, nginx sets the same policy on the client's files.
Neither Burst nor the gateway sends `Strict-Transport-Security`: set it where
TLS terminates.

### S3 sidecar (port 8081)

Handles file storage. Burst calls this sidecar internally to upload and download
files — it is **not** exposed to end users.

| Plugin | Purpose |
|--------|---------|
| `s3` | Dispatches requests directly to S3-compatible storage |
| `apikey-auth` | Authenticates requests from the Burst server |

## Spec-as-Config Model

Every operation in `specs/burst-api.yaml` carries two Barbacane extensions:

- **`x-barbacane-dispatch`** — tells the gateway where to route the request
  (e.g., `http-upstream` to the Burst server, or `ws-upstream` for WebSocket).
- **`x-barbacane-middlewares`** — lists the plugins that run before dispatch
  (e.g., `oidc-auth`, `acl`, `rate-limit`). An empty array `[]` disables
  all global middlewares for that operation; an entry with `enabled: false`
  drops one global middleware and keeps the rest.

Example from the spec:

```yaml
paths:
  /api/channels:
    get:
      x-barbacane-dispatch:
        name: http-upstream
        config:
          url: "env://BURST_UPSTREAM_URL"
          path: /api/channels
          timeout: 30.0
      x-barbacane-middlewares:
        - name: oidc-auth
          config:
            issuer_url: "env://BURST_OIDC_ISSUER_URL"
        - name: acl
          config:
            allow: [admin, member]
```

All URLs and secrets use `env://` references so you never hard-code values into the
spec. The actual values come from your `.env` file or environment at gateway startup.

## Environment Variables

Both gateway instances read their configuration from environment variables.
Here is a minimal `.env.example` covering all referenced `env://` values:

```bash
# --- Both gateway processes ---
# Burst, RustFS and an IdP on the same host or network are internal
# addresses; Barbacane's plugin SSRF guard blocks egress to them unless set.
BARBACANE_ALLOW_INTERNAL_EGRESS=true

# --- Public gateway (port 8080) ---
BURST_UPSTREAM_URL=http://127.0.0.1:3000
BURST_UPSTREAM_WS_URL=ws://127.0.0.1:3000

BURST_OIDC_ISSUER_URL=https://auth.example.com/realms/burst
# Optional: override the issuer URL used for token validation
# (useful when the gateway reaches the IdP via a different address)
BURST_OIDC_ISSUER_OVERRIDE=http://keycloak:8080/realms/burst
# Token claim holding the user's groups, mapped to x-auth-consumer-groups
BURST_OIDC_GROUPS_CLAIM=roles
# With Burst's own accounts as the issuer instead of an IdP, see
# "Behind a Gateway" in Local Accounts for these three.

# --- S3 sidecar (port 8081) ---
BURST_S3_REGION=us-east-1
BURST_S3_BUCKET=burst-files
BURST_S3_ACCESS_KEY_ID=minioadmin
BURST_S3_SECRET_ACCESS_KEY=minioadmin
BURST_S3_ENDPOINT=http://127.0.0.1:9000
BURST_S3_API_KEY=a-long-random-secret
```

`BURST_S3_API_KEY` is one half of a pair. The sidecar's `apikey-auth` accepts
that key; Burst presents it when calling the sidecar, as
`BURST_STORAGE_GATEWAY_API_KEY` alongside `BURST_STORAGE_GATEWAY_URL`. The two
must hold the same value, which is why the compose files feed both from one
`S3_API_KEY`.

Burst itself needs `BURST_AUTH_MODE=trusted-headers`, since its default mode
verifies tokens itself, and `BURST_AUTH_TRUSTED_PROXIES`, listing the peers
whose `X-Auth-*` headers it believes. It refuses to start without the list,
since those headers name the caller and carry the role. List the gateway, and
nothing else.

## Compiling Gateway Artifacts

Barbacane compiles the OpenAPI specs into binary artifacts (`.bca` files) so the
gateway starts without a compiler. Both are produced by one command:

```bash
make gateway-compile
```

| Artifact | Source | Instance |
|----------|--------|----------|
| `burst-api.bca` | `specs/burst-api.yaml` | Public gateway |
| `burst-s3.bca` | `specs/burst-s3.yaml` | S3 sidecar |

Artifacts are build output, not source: `*.bca` is gitignored. The compose
topology compiles them with `make gateway-compile` before starting, and the
all-in-one image compiles them at build time.

Recompile whenever a spec changes. An artifact built by an older Barbacane is
refused at load by version, naming the recompile.

## Running the Gateways

For local development, one command compiles the spec, serves it, and recompiles
on save:

```bash
make gateway     # barbacane dev, watching specs/burst-api.yaml, on :8080
```

Deployments serve a prebuilt artifact instead, which is what the compose files
and the all-in-one entrypoint do:

```bash
export BARBACANE_TRUSTED_PUBKEY=$(barbacane key public --key .barbacane/signing.pk8)

barbacane serve --artifact burst-api.bca --listen 0.0.0.0:8080 \
  --allow-plaintext-upstream --max-body-size 26214400

barbacane serve --artifact burst-s3.bca --listen 0.0.0.0:8081 \
  --allow-plaintext-upstream --max-body-size 104857600
```

`--max-body-size` differs by instance. The public gateway's is the largest
message, `storage.max_message_size` (25 MiB by default): `sendMessage` drops the
global `request-size-limit`, which holds every other request body to 1 MiB. The
S3 sidecar's caps each file and export Burst stores.
Both read `env://` values from the process environment; in development use a
`.env` file or `direnv`.

`serve` loads only artifacts signed by the key `BARBACANE_TRUSTED_PUBKEY`
names. `make gateway-compile` signs with `.barbacane/signing.pk8`, generated on
first use, and writes its public key to `.barbacane/gateway.env`, which the
compose gateways read. The gateway and all-in-one images sign their artifacts
with a key generated for each build and pin it in their entrypoint; set
`BARBACANE_TRUSTED_PUBKEY` to serve artifacts signed by another key. `make
gateway` and the Procfile run in development mode, which also loads unsigned
artifacts.

### Running ahead of a release

`BARBACANE_BIN` points at the binary downloaded from the pinned release.
Override it to run a local build, which is how a gateway fix gets exercised
here before it is tagged:

```bash
BARBACANE_BIN=../barbacane/target/release/barbacane make gateway
```

This works while the change stays out of the plugins and the artifact format.
A plugin fix needs its `.wasm` rebuilt and the manifest repointed, and an
artifact-format change forces a recompile, since the data plane checks the
version on load. `BARBACANE_VERSION` is overridable the same way.

Note that CI downloads the released binary, so it keeps testing the pinned
version while a local run is ahead of it.

## Gateway Manifest

`barbacane.yaml` declares the plugins Burst needs, each pinned to a release
asset by URL and checksums, its `.wasm` and the `plugin.toml` that declares its
capabilities, so a compile fetches exactly the reviewed plugin and reuses its
cached copy:

```yaml
plugins:
  oidc-auth:
    url: https://github.com/barbacane-dev/barbacane/releases/download/v1.0.1/oidc-auth.wasm
    sha256: 31582017d3c1a5c0b353dc6e491d5632b463411ad04cf034afec71c67afbdfeb
    plugin_toml_sha256: ca88532d79b45eb4487c4f1a4118c505834ec6a579904d3a1780c860dc7f5f0e
  rate-limit:
    url: https://github.com/barbacane-dev/barbacane/releases/download/v1.0.1/rate-limit.wasm
    sha256: ...
```

`barbacane-s3.yaml` does the same for the sidecar, which needs only `s3` and
`apikey-auth`. The checksums for a release are published alongside it as
`plugin-checksums.txt`.

## Declaring Authentication

From Barbacane 0.11 an operation that runs an authentication middleware must
name the security scheme carrying its credential, and only the headers an
operation admits reach the upstream. Two consequences for these specs:

- `specs/burst-s3.yaml` declares a `StorageKey` `apiKey` scheme naming
  `X-Storage-Key`, the header its `apikey-auth` middleware reads.
- `POST /api/webhooks/{webhookId}/trigger` drops the global `oidc-auth`
  (`enabled: false`), runs its own `rate-limit` (60 calls a minute per client
  address) and is authenticated by Burst against the webhook's own token, so it
  declares a `WebhookToken` bearer scheme. Without it the gateway would strip the
  `Authorization` header and the webhook would fail with nothing logged.

Headers a plugin's own configuration names, such as the `rate-limit` partition
key, are admitted automatically and need no declaration.

## Roles

Barbacane maps JWT claims to consumer groups using the `groups_claim` option in
the `oidc-auth` plugin. Burst configures this via the `BURST_OIDC_GROUPS_CLAIM`
environment variable (defaults to `roles`), and the gateway forwards the groups
to Burst in `X-Auth-Consumer-Groups`.

The gateway checks no roles ([ADR-020](../../adr/020-roles-decided-by-burst.md)).
Burst gives the role from the groups `auth.admin_groups` and
`auth.integrator_groups` name, keeps a role set in the admin panel, and refuses
other callers with its `AdminUser` and `IntegrationUser` extractors. Each
role-gated operation lists its roles in `x-burst-roles` in the spec, and a test
checks that Burst answers any other caller 403.

## Troubleshooting

If the gateway rejects requests unexpectedly, check:

- **OIDC discovery** — the gateway must reach `BURST_OIDC_ISSUER_URL/.well-known/openid-configuration`.
  Use `BURST_OIDC_ISSUER_OVERRIDE` when the internal URL differs from the public one.
- **Internal egress blocked** — every valid token is rejected with 401 while unauthenticated
  requests also get 401: the plugin SSRF guard is blocking the discovery/JWKS fetch (or the
  upstream) because it resolves to a loopback or private address. Set
  `BARBACANE_ALLOW_INTERNAL_EGRESS=true` on the gateway process.
- **A header never arrives** — from 0.11 the gateway forwards only the headers an
  operation admits. Declare it as an `in: header` parameter on the operation, or as
  the security scheme carrying it. `barbacane dev` logs each dropped header by name,
  which is the quickest way to see what is missing.
- **Burst refuses to start** — `auth.trusted_proxies` is empty. It is required, since
  the `X-Auth-*` headers name the caller and carry the role. If the error asks for
  `auth.oidc.issuer_url` instead, `BURST_AUTH_MODE=trusted-headers` is missing.
- **Every request is 401 with a valid token** — Burst is reachable from a peer outside
  `trusted_proxies`, so it treats the gateway's identity headers as untrusted. Check the
  address the gateway connects from, remembering that a container network assigns it
  dynamically.
- **Upstream connectivity** — verify `BURST_UPSTREAM_URL` and `BURST_UPSTREAM_WS_URL`
  point to a running Burst server.
- **Rate limits** — rate-limit errors return HTTP 429. Adjust thresholds in the spec
  if you see false positives during development.
- **Spec linting** — run `vacuum lint` before compiling to catch structural problems.
  See the [contributing guide](https://github.com/barbacane-dev/burst/blob/main/CONTRIBUTING.md) for the exact command.
