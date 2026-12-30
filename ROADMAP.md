# Roadmap

Prioritised development roadmap for Burst.

## What ships as v1.0?

v1.0 is the public release. It covers Milestones 1–9 (the messaging core, integration surface and SSO) plus Milestones 10–13: an all-in-one install of one container and PostgreSQL, local accounts, the remainder of the [ADR-002](adr/002-core-feature-set.md) feature set, and the public release itself. Milestones 1–9 are complete.

**v1.0 is not a feature-complete product.** It is the smallest version that proves the core hypothesis: a focused, fully open-source messaging tool with no feature gating and no user cap beats the alternatives for teams that need reliability and operational simplicity over breadth.

**v1.0 success looks like:** at least three external teams self-hosting Burst as their primary internal messaging tool within 6 months of public release, with no blocking issues caused by missing core features.

**Deployments at v1.0 ([ADR-018](adr/018-all-in-one-default-install.md)):**
- **All-in-one (default):** one container running Barbacane and Burst, plus PostgreSQL. Local accounts and/or an external OIDC provider.
- **Multi-service compose and the Helm chart:** the gateway, Burst and the web client as separate services, for several nodes.

Every deployment has Barbacane in front of Burst, owning rate limits, body limits, security headers, CORS and the WAF. Burst run without the gateway (`auth.mode = "oidc"`) is for development and trusted networks.

**Known gaps at v1.0:**
- No LDAP auth. Teams with LDAP-only directories use an OIDC bridge (e.g., Keycloak in front of LDAP). LDAP is planned for M14.
- No mobile push notifications. Browser notifications work only while a tab is open. Web push from an installable app is the first Milestone 14 item.
- No link unfurling. Links are rendered as plain clickable text in v1.
- Bots have no working credential: `oidc-auth` refuses the API keys Burst issues, and the gateway configures no other bot credential. Keys authenticate only against Burst run without the gateway, until the gateway items of Milestone 14's machine credentials ship.
- Local accounts and an external IdP cannot both be active until the gateway supports two issuers on one route ([ADR-015](adr/015-local-accounts.md), [barbacane#497](https://github.com/barbacane-dev/barbacane/issues/497)).
- No desktop client. The web app is the only client, so notifications stop when the tab is closed. A Tauri shell is in Milestone 14.
- No importer. A team moving from Slack starts with an empty history until the Milestone 14 importer.

**Pre-release gates (must complete before tagging v1.0):**
- Licensing ADR completed and committed. Done.
- `moderator` and `guest` resolved. Done: both are enforced through the permission matrix in `burst-core/src/permissions.rs`. A moderator moderates the channels they belong to; a guest reaches only the channels someone added them to, and cannot browse or join public channels, create channels or start direct messages.
- Milestones 10–13 complete.
- Repo made public.

---

## Milestone 1 — Foundation

Scaffold the project, prove the architecture, get a message on screen.

### Backend

- [x] Workspace setup — Cargo workspace with `burst`, `burst-core`, `burst-server` crates (ADR-008)
- [x] Configuration loading — TOML config + env var overrides (ADR-009)
- [x] Database setup — sqlx connection pool, migration runner on startup (ADR-009)
- [x] User model — `users` table, CRUD endpoints, JIT provisioning from `X-Auth-Consumer` (ADR-006, ADR-007)
- [x] Local auth — `POST /auth/login`, JWT issuing, refresh tokens (ADR-006)
- [x] Health endpoints — `/health/live`, `/health/ready` on admin port 3001 (ADR-009)

### Frontend

- [x] Vite/React/Tailwind scaffold — project structure per ADR-013
- [x] Login page — local auth flow
- [x] App shell — sidebar, channel header, main content area

### Infrastructure

- [x] Initial database migrations (ADR-007)
- [x] Docker Compose for local development (Burst + PostgreSQL + Barbacane)
- [x] CI pipeline — fmt, clippy, unit tests, OpenAPI lint (ADR-012)
- [x] OpenAPI spec — `specs/burst-api.yaml` with auth and user endpoints + Barbacane gateway config (ADR-005, ADR-006)

---

## Milestone 2 — Channels & Messages

Core messaging: create channels, send and receive messages via REST.

### Backend

- [x] Channel model — `channels`, `channel_members` tables, CRUD endpoints (ADR-007)
- [x] Message model — `messages` table, send/list/edit/delete endpoints (ADR-007)
- [x] Cursor-based pagination — UUIDv7 cursors on message listing (ADR-005, ADR-007)
- [x] Channel membership — join, leave, invite, member list
- [x] Soft deletes — message deletion preserves timeline (ADR-007)
- [x] ProblemDetails errors — `urn:burst:error:*` error types (ADR-005)

### Frontend

- [x] Channel sidebar — channel list, create channel dialog
- [x] Message list — display messages with author, timestamp
- [x] Message composer — text input, send on Enter
- [x] Channel switching — load messages on channel select

---

## Milestone 3 — Real-time

WebSocket connection, live message delivery, presence, typing indicators.

### Backend

- [x] WebSocket upgrade — Axum route, auth via first frame (ADR-004)
- [x] In-process broker — tokio broadcast channels for event fan-out (ADR-004)
- [x] Persist-first flow — insert message → broadcast to subscribers (ADR-004)
- [x] Event envelope — typed events with UUIDv7 IDs (ADR-004)
- [x] Presence tracking — online/away/offline with 30s grace period (ADR-004)
- [x] Typing indicators — `typing.start`/`typing.stop` events (ADR-004)
- [x] Gap-fill on reconnect — send missed events since last event ID (ADR-004)

### Frontend

- [x] WebSocket client — connection, reconnection with exponential backoff (ADR-013)
- [x] Live message delivery — new messages appear without refresh
- [x] Typing indicator — "Nicolas is typing..." below message list
- [x] Presence indicators — online dot on user avatars
- [x] Optimistic message sending — WS delivery used instead (avoids race duplicates)

---

## Milestone 4 — Threads, Reactions, DMs

Complete the core messaging experience.

### Backend

- [x] Threaded replies — `thread_id` on messages, thread listing endpoint (ADR-007)
- [x] Reactions — add/remove reactions per message (ADR-007)
- [x] Custom emoji — `custom_emojis` table, upload endpoint, admin-only (ADR-007)
- [x] Direct messages — DM channel creation via `POST /dms`, find-or-create (ADR-007)
- [x] Group DMs — multi-participant DM channels (ADR-007)
- [x] Mentions — `@username` parsing, mention persistence — completed in M6

### Frontend

- [x] Thread panel — side panel with replies, reusing message components
- [x] Reaction picker — emoji hover menu, reaction pills on messages
- [x] DM list — separate section in sidebar with New DM dialog
- [x] Mention autocomplete — `@` trigger in composer — completed in M6
- [x] Unread counts — per-channel badge, cleared on visit

---

## Milestone 5 — Search & File Sharing

Find messages and share files.

### Backend

- [x] PostgreSQL full-text search — `search_vec` trigger, search endpoint (ADR-003, ADR-007)
- [ ] Search trait — unified interface for PG FTS and Typesense (ADR-003) — deferred to M8 (ships with Typesense)
- [x] File upload — multipart form, storage trait, local FS backend (ADR-011)
- [x] File download — access control, Content-Disposition headers (ADR-011)
- [x] Image metadata — dimension extraction on upload (ADR-011)
- [x] File constraints — size limits, blocked extensions (ADR-011)

### Frontend

- [x] Search — input with debounce, results with highlighted matches, channel context
- [x] File upload — drag-and-drop or button in composer
- [x] File preview — inline images, download link for other types
- [x] Virtualised message list — react-virtuoso for large channel histories (ADR-013) — completed in M6

---

## Milestone 6 — Polish, Admin & UX Completeness

Notifications, pins, administration, and the UI features needed before v1.0 is usable end-to-end.

### Backend

- [x] Notification preferences — per-channel settings in `channel_members.notify` (ADR-007)
- [x] Pinned messages — pin/unpin endpoints, `pinned_messages` table (ADR-007)
- [x] Channel archival — archive/unarchive, read-only mode (ADR-007)
- [x] Admin endpoints — user management, channel management, instance settings
- [x] Audit log — append-only log of admin actions (ADR-007)

### Frontend

- [x] Markdown rendering — react-markdown + remark-gfm (ADR-013)
- [x] Browser notifications — Notification API for new messages when tab unfocused
- [x] Notification preferences — per-channel settings in UI (settings page)
- [x] Pinned messages — pin/unpin action, pinned messages panel
- [x] Admin panel — user list, channel management, audit log
- [x] Settings page — profile editing, notification preferences, theme toggle
- [x] Accessibility — skip-to-content, ARIA roles/labels, keyboard navigation (ADR-013)
- [x] Dark mode — class-based toggle with localStorage persistence (ADR-013)

> **Note:** Markdown rendering is placed here, not M7, because messages without formatting look visually incomplete. M5 delivers the ability to send and search messages; M6 makes them look right.

---

## Milestone 7 — Production Readiness

Observability, S3 storage, multi-node hardening. **Completing this milestone = v1.0 candidate.**

### Backend

- [x] Prometheus metrics — HTTP, DB, WebSocket, search metrics on admin port (ADR-010)
- [x] Distributed tracing — OpenTelemetry spans, OTLP export (ADR-010)
- [x] Structured logging — JSON to stdout with trace correlation (ADR-010)
- [x] S3 storage via Barbacane — gateway storage backend using S3 dispatcher (ADR-011)
- [x] PG LISTEN/NOTIFY broker — multi-node event synchronisation (ADR-004)
- [x] Graceful shutdown — SIGTERM handling, WebSocket close frames (ADR-009)
- [x] Deferred file cleanup — background job for soft-deleted attachment removal (ADR-011)

### Infrastructure

- [x] Docker image — multi-arch, minimal base (ADR-009)
- [x] GitHub Actions release workflow — build binaries, publish Docker image on tag
- [x] Barbacane spec for production — S3 dispatcher routes, OIDC auth, ACL rules (ADR-006, ADR-011)
- [x] Licensing — Apache-2.0 (LICENSE)

---

## Milestone 8 — Integration Surface

Webhooks, bot accounts, and enhanced search. **Post-v1.0.**

Webhooks and bots multiply the value of a stable core — they are not the thing being validated in v1. Shipping the REST API first (M1–M2) gives integrators a path forward while the webhooks layer is built properly.

### Backend

- [x] Incoming webhooks — receive messages via URL, `webhooks` table, bearer token auth bypasses OIDC (ADR-007)
- [x] Outgoing webhooks — post events to external URLs, HMAC-SHA256 signing, retry with exponential backoff (ADR-007)
- [x] Bot user accounts — `is_bot` flag, credentials managed by Barbacane `apikey-auth` plugin (ADR-006)
- [x] `integrator` role — manages webhooks and bots without full admin access, `IntegrationUser` extractor
- [ ] Typesense integration — async message sync, search via Typesense backend (ADR-003)

### Frontend

- [x] Webhook management — Webhooks tab in admin panel (create, list, delete, trigger URL display)
- [x] Bot management — Bots tab in admin panel (create, list, deactivate)
- [x] Role-filtered admin tabs — integrators see only Webhooks and Bots

---

## Milestone 9 — OIDC & SSO

Production-grade SSO documentation and JIT provisioning refinement.

- [x] Barbacane OIDC configuration — Google OIDC with oidc-auth plugin (ADR-006). GitHub deferred (requires OIDC bridge).
- [x] JIT provisioning refinement — claim mapping (name, email, picture), profile re-sync on login (ADR-006)

---

## Milestone 10 — Hygiene & Barbacane 0.11

Bring the repository current and close the identity-header trust gap. No product changes.

- [x] Merge open dependency updates; fix the failing `actions/checkout@v7` CI run (#97, #99). The remaining twenty-two dependabot pull requests were resolved in #106 and #107: seventeen were no-ops the lockfiles already carried, `actions/checkout@v7` was already applied everywhere, and the four held majors (sha2, hmac, rand, action-gh-release) went in (#92)
- [x] Bump Barbacane 0.6.3 → 0.10.0 — plugin URLs and SHA256 in `barbacane.yaml` / `barbacane-s3.yaml`, `barbacane-standalone` image tag, `BARBACANE_VERSION` in CI and Makefile (#98). Gateway processes need `BARBACANE_ALLOW_INTERNAL_EGRESS=true`: 0.8+ blocks plugin egress to loopback/private upstreams by default
- [x] Bump Barbacane 0.10.0 → 0.11.0. The gateway forwards only the headers an operation admits and refuses an operation running an authentication middleware without a security scheme, so `burst-s3.yaml` declares a `StorageKey` apiKey scheme and the incoming-webhook operation declares a `WebhookToken` bearer scheme (its `security: []` would otherwise have dropped the credential the upstream validates). Clears the 0.10 blocker where the data plane rejected the artifact with `plugin 's3' violates its declared capabilities`: 0.11 plugin binaries carry their manifest and config schema inside the `.wasm`
- [x] Replace the manual compile-serve loop in `make gateway` with `barbacane dev`, which recompiles on spec changes (Barbacane 0.11 gave `dev` the request-limit and log-format flags, barbacane-dev/barbacane#177)
- [x] `[auth] mode` + `trusted_proxies` — refuse `X-Auth-*` headers from unlisted peers; refuse to start in `trusted-headers` mode without a list (ADR-014)
- [x] Fix role re-sync overwriting `PATCH /api/admin/users/{id}` on the next request (`sync_profile_from_claims`)
- [x] Remove the dead `[auth]` section from `burst.toml.example`; default `LOGIN_LOCAL` off in `docker/env.sh` until ADR-015 gives the form a backend
- [x] Remove the unused `tower-http` `cors` feature

---

## Milestone 11 — All-in-One Install

One container running Barbacane and Burst, plus PostgreSQL, is the default install. The gateway inside it owns edge security; Burst keeps the protections that depend on its own data. PostgreSQL is the only database (ADR-018).

### Backend

- [x] OIDC token validation — discovery, JWKS cache with rotation, issuer/audience/skew checks, producing the existing `AuthUser`, for Burst run without the gateway (ADR-014)
- [x] `/ws` accepts `?access_token=` and validates it with the same path
- [x] SPA served from the binary with `index.html` fallback; `/env.js` rendered from config
- [x] Uploads stop reading a file once it passes `storage.max_file_size`, and a body over a handler's read limit answers `413`

### Gateway

- [x] The all-in-one image serves the web client through Burst: the gateway routes the client's paths to Burst's web router, and the image no longer uploads the client to S3
- [x] The all-in-one image stores files on a local volume by default; S3 through the storage sidecar stays available, and RustFS is optional
- [x] Rate limit on the incoming webhook endpoint, declared in the spec
- [x] The gateway's request limit and Burst's file limits agree: a file Burst accepts is never refused by the gateway, the `request-size-limit` middleware keeps every operation without uploads at 1 MiB, and the web client's composer checks the server's file limit instead of a fixed 10 MB
- [x] `Referrer-Policy` and `Permissions-Policy` on every response, set by the gateway beside Barbacane's `X-Frame-Options` and `X-Content-Type-Options`
- [x] The all-in-one image serves HTTPS when given a certificate: a mounted certificate and key make the entrypoint start the gateway with `--tls-cert` and `--tls-key`, and renewed files are loaded without a restart. Plain HTTP stays for platforms and proxies that terminate TLS (ADR-018)
- [ ] Certificates from Let's Encrypt for a domain name set in the environment, obtained and renewed over ACME, so a team has no certificate to manage. The gateway owns the edge, so ACME belongs in Barbacane, which has none yet ([barbacane#623](https://github.com/barbacane-dev/barbacane/issues/623)); otherwise an ACME client in the image writes the certificate files the gateway reloads

### Testing & CI

- [x] OIDC-mode integration harness with a test issuer and JWKS; trusted-headers tests with and without a matching peer
- [x] CI builds the all-in-one image and runs the smoke suite against it

### Infrastructure & docs

- [x] Compose file with two services (the all-in-one image and `postgres`) and a quick start
- [x] Backup and restore documented as one command each, covering the database and the files volume
- [x] PostgreSQL's major version pinned in the compose files, and the upgrade from one major version to the next documented
- [x] Docs restructured around the all-in-one install and the installs for several nodes; Burst without the gateway documented for development and trusted networks only

---

## Milestone 12 — Local Accounts

Sign in without an identity provider (ADR-015).

### Backend

- [x] Argon2id password hashing; minimum length 12
- [x] `POST /api/auth/login`, `/refresh`, `/logout`; `sessions` table with hashed, rotating refresh tokens
- [x] ES256 signing key generated on first start; `/.well-known/jwks.json`
- [x] First-run admin bootstrap (endpoint and `burst admin create`); disabled once a user exists; the endpoint asks for a setup token, configured or generated at start and logged
- [x] Invitations; open self-registration as an instance setting, off by default
- [x] Admin password reset; session revocation on deactivation
- [x] Changing your own password, which ends your other sessions
- [x] Login throttling per account; per client address as a gateway rate limit on `/api/auth/login` (ADR-018)

### Frontend

- [x] Login form targets `/api/auth/login`; shown only when local accounts are enabled (`/env.js` setting replaces `LOGIN_LOCAL`)
- [x] Refresh token kept in an HttpOnly cookie; the client refreshes before expiry and after a `401`, tabs taking turns
- [x] First-run setup page
- [x] Invitation acceptance page, and a sign-up page while registration is open
- [x] Admin panel: reset password, invitation management
- [x] Admin panel: create a user with a password
- [x] Settings: change your password

### Gateway tier

- [x] `/api/auth/*` declared unauthenticated in the spec; `oidc-auth` configurable with Burst as issuer
- [x] The all-in-one image uses Burst as the gateway's issuer when no identity provider is configured, and turns local accounts off when one is

---

## Milestone 13 — Declared Scope & Public Release (v1.0)

Finishes the ADR-002 feature set, then ships.

### Declared scope (ADR-002)

Named in the feature set and carried by no earlier milestone. Promoted into v1.0 on 2026-09-24 rather than deferred, because shipping a declared scope short of itself is the thing the positioning cannot afford.

- [x] `@channel` and `@here`: parse and persist channel-wide mentions, route notifications honouring per-channel preferences (ADR-002, ADR-007)
- [x] Mention autocomplete offers `@channel` and `@here`, both highlighted in rendered messages (ADR-013)
- [x] Search filters: `from`, `before`, `after` and `hasFile` on `GET /api/search/messages` (ADR-002)
- [x] Search over file names: attachment names indexed and returned beside message hits (ADR-002, ADR-011)
- [x] Search UI: filter controls, file results distinguished from message results (ADR-013)
- [x] Do-not-disturb: user-level mute with a daily schedule, suppressing notification delivery (ADR-002)
- [x] Do-not-disturb UI: toggle and schedule in settings, indicator beside the avatar (ADR-013)
- [x] Custom status: status text and emoji on the user, broadcast as a presence event (ADR-002, ADR-004)
- [x] Custom status UI: set and clear, shown in the member list and on profiles (ADR-013)
- [x] Data export: admin-triggered export of messages and files, run as an async job with a download, scoped to the instance or one channel (ADR-002, ADR-011)
- [x] Data export UI: admin panel tab to request, follow and download an export (ADR-013)

### Release

- [x] Bump Barbacane 0.12.2 → 1.0.0. `barbacane serve` loads only signed artifacts: `make gateway-compile` signs with a key generated per checkout and writes its public key for the compose gateways and CI, and the gateway and all-in-one images sign with a key generated per build and pin it in their entrypoint. Both specs compile unchanged
- [ ] Footprint comparison published: resident memory, process count, installed packages and cold start for the all-in-one install, PostgreSQL included, against a Zulip install at the same daily active user count, on the same hardware ([ADR-016](adr/016-competitive-position-reassessment.md)). The deliverable is the measurement, whatever it shows
- [ ] README rewritten around the all-in-one quick start; positioning against user caps and SSO gating in the alternatives, and against the footprint of the fully open alternative
- [ ] Repo made public; v1.0 tagged
- [ ] Announcement and a place for feedback (discussions or issues templates)

---

## Milestone 14: Adoption

What a team needs to try Burst and then make it its primary messaging tool: a deploy button that needs no server of its own, alerts on every device, its workspace as code, its directory, its integrations and its history. API keys come first, since the OpenTofu provider and bots both need them. The installable app follows, because a primary tool that cannot reach a phone fails the v1.0 success criterion.

### Machine credentials

- [x] API keys issued and hashed in Burst, each bound to a role (`admin` or `integrator`) and validated by the ADR-014 auth path, so bots and the OpenTofu provider work without the gateway; issuance, rotation and revocation endpoints and admin UI; the audit log names the key that acted (ADR-017)
- [ ] RFC 7662 introspection endpoint for API keys: the keys stay in Burst's database, so the gateway verifies one by asking Burst (ADR-017)
- [ ] Keys also read from an `X-API-Key` header, their place in the gateway tier: the gateway tells security alternatives apart by where each credential travels, so a key cannot share `Authorization: Bearer` with the identity provider's token there ([barbacane#587](https://github.com/barbacane-dev/barbacane/issues/587)). `Authorization: Bearer` keeps working when Burst is reached directly; the OpenTofu provider sends the header, which works in both tiers (ADR-017)
- [ ] Gateway tier: the spec offers the key as an `apiKey` scheme in that header, as an alternative to the identity provider's token, verified against the introspection endpoint. Needs two Barbacane features: admitting a request that satisfies any one of an operation's security requirements ([barbacane#587](https://github.com/barbacane-dev/barbacane/issues/587)), and a middleware that verifies a key read from a header by introspection, since `oauth2-auth` reads only `Authorization: Bearer` (ADR-017)

### Installable app and web push

The existing Vite build becomes an installable web app, served by each instance from its own origin (ADR-013, ADR-019).

- [x] Web app manifest and icons, maskable included; installable from desktop browsers, Android, and the iOS 16.4+ home screen
- [ ] Service worker with `push` and `notificationclick` handlers that open the channel or thread; navigations to `/api/*`, `/ws` and the OIDC callback go to the network
- [x] Every serving path (nginx, and the Burst binary, which serves the client in the all-in-one image) serves `sw.js`, `manifest.webmanifest` and `env.js` with `Cache-Control: no-cache`; `env.js` is never precached
- [x] A "new version available" prompt instead of a silent reload, so an update never discards a draft
- [ ] Web push (RFC 8030, RFC 8291, RFC 8292): VAPID key pair generated on first start; `push_subscriptions` table; subscribe and unsubscribe endpoints; subscriptions answered 404 or 410 are deleted (ADR-007)
- [ ] Delivery for direct messages, mentions, `@channel` and `@here`, honouring per-channel preferences and do-not-disturb, skipped while the user is active in a client (ADR-002, ADR-004)
- [ ] Instance setting to send notifications without message text, so content stays off the browser vendors' push services
- [ ] Settings: push on or off per device; list and revoke devices (ADR-013)
- [ ] Gateway tier: subscription endpoints declared in the spec

### Infrastructure as code

Workspaces managed with OpenTofu or Terraform: channels, memberships, group bindings, webhooks, bots and emoji, with drift in every plan ([ADR-017](adr/017-infrastructure-as-code.md)).

- [x] `x-burst-resource` on every operation of a manageable resource, and a test that fails when a marked resource lacks one of create, read, update and delete (ADR-005)
- [x] Admin operations for any channel's configuration without membership: `GET /api/admin/channels/{id}` and members under `/api/admin/channels/{id}/members`; a channel created through them does not make the caller a member; never any messages
- [x] Single reads for every managed resource: `GET /api/admin/bots/{id}`, `GET /api/admin/emojis/{id}`, a channel member by user ID; archive and unarchive succeed without change when already done
- [x] `GET /api/version` with the server and API versions; the release workflow attaches the spec as `burst-api-<version>.yaml`
- [x] Group bindings (channel, group, role): applied at sign-in and at each profile sync, and to users whose last known groups match when a binding is created or changed; the memberships they grant are recorded as such and removed with the group or the binding, while memberships added by hand are never touched (ADR-006, ADR-007)
- [x] Members panel shows the memberships a binding granted and does not offer to remove them (ADR-013)
- [x] OpenTofu provider in [barbacane-dev/terraform-provider-burst](https://github.com/barbacane-dev/terraform-provider-burst): typed client from oapi-codegen, resource descriptors generated from the spec, `burst_channel`, `burst_channel_member`, `burst_channel_group_binding`, `burst_webhook`, `burst_bot`, `burst_api_key`, `burst_custom_emoji`, `burst_user_role`, data sources `burst_channel` and `burst_user`, import by ID, acceptance tests with OpenTofu and Terraform against Burst with the mock OIDC server
- [x] Signed provider releases on the OpenTofu and Terraform registries as `barbacane-dev/burst`, generated from the spec of a Burst release

### One-click deploys

A team tries Burst from a button on a container platform, with no server of its own to run. The button provisions the all-in-one image and PostgreSQL, the default install of [ADR-018](adr/018-all-in-one-default-install.md). Needs the first-run setup token (Milestone 12) and the all-in-one image's local files volume (Milestone 11). Serverless platforms are out of scope.

- [ ] Deploy buttons for Render (Blueprint), Railway (template) and DigitalOcean App Platform (app spec), each provisioning managed PostgreSQL, the all-in-one image with local accounts on, and storage for files: a persistent disk, or the platform's S3-compatible storage where it offers no disk
- [ ] Each button generates the first-run setup token as a secret environment variable, so a new instance is not open to whoever finds its URL first
- [ ] The gateway trusts the platform's proxy for the client address (`BARBACANE_TRUSTED_PROXIES`), so per-address rate limits count each client rather than the proxy
- [ ] The image tag in each platform file follows releases, bumped by release-please like the compose files
- [ ] Before a platform's button is listed, the smoke suite passes against a deployment on it, WebSocket events included
- [ ] A docs page per platform: what the button provisions, its cost at the smallest plan that fits, backups, and upgrading by changing the image tag; the README quick start offers the buttons beside the compose file

### Desktop app

Every alternative ships a desktop app, and the open-source ones wrap Electron; a Tauri shell extends the footprint argument of ADR-016 to the client.

- [ ] Tauri v2 shell that loads the instance's own web client from its URL, entered at first launch, instead of bundling one: the client always matches its server's API, and the instance needs no CORS rule or custom OIDC redirect for it. Tauri IPC is granted to that origin only (ADR-003)
- [ ] A synchronous runtime check routes notifications through the native plugin in the shell and through the service worker in a browser
- [ ] Native notifications, unread badge, close to tray so alerts continue with the window closed, start at login
- [ ] Release workflow builds macOS, Windows and Linux packages: macOS signed and notarized, Windows signed, with an update channel for the shell

### Directory and integrations

- [ ] LDAP, gateway tier: the Barbacane `ldap-auth` plugin; groups arrive as `x-auth-consumer-groups` like every other auth plugin, so the spec change is a middleware swap (ADR-006)
- [ ] Slack-compatible incoming webhooks: accept Slack's payload (`text`, plus the fallback text of `attachments` and `blocks`) beside `content`, so a tool with a Slack target posts to Burst unchanged (ADR-007)
- [ ] Documented recipes for GitHub Actions, Alertmanager, Grafana and Sentry, each covered by a test that posts the tool's sample payload
- [ ] Slack-compatible slash commands: an integrator registers a command and its URL; each call posts Slack's form fields (`command`, `text`, `user_id`, `user_name`, `channel_id`, `channel_name`, `response_url`, `trigger_id`, `token`) signed with Slack's `X-Slack-Signature` scheme, and Burst reads Slack's reply (`response_type` of `in_channel` or `ephemeral`, and `text`). A handler written for Slack or Mattermost changes only its URL and its secret (ADR-007)
- [ ] `response_url` for replies after the 3-second deadline, such as a job runner's result: up to five replies within 30 minutes, through a gateway route that authenticates with the token in its URL and is rate limited, like the incoming webhook endpoint
- [ ] Composer autocomplete for registered slash commands (ADR-013)

### Migration

- [ ] Slack importer: `burst import slack <export.zip>` brings channels, members (matched by email, otherwise created deactivated), messages, threads, reactions and files (ADR-007, ADR-011)
- [ ] Imported messages keep their author and timestamp and are indexed for search; a dry run reports what will be created; a second run imports nothing twice

---

## Milestone 15: Mattermost Import & Polish

- [ ] Mattermost importer from its bulk export, sharing the Slack importer's mapping and dry run; its docs say that Playbooks are not imported
- [ ] Syntax highlighting in fenced code blocks, loaded on demand (ADR-013)
- [ ] Message retention: instance-wide and per-channel "delete messages older than N days", run by the cleanup job and recorded in the audit log (ADR-007)

---

## Future Considerations

Not committed — revisit when demand or opportunity arises.

| Item | Context | ADR |
|------|---------|-----|
| Native mobile apps | Web push from the installable app (Milestone 14) carries alerts on Android and iOS. Native apps need per-platform certificates, store distribution and a relay service for APNs and FCM; revisit if the installable app falls short, on iOS in particular. | ADR-002 |
| Link unfurling | In-scope in ADR-002 but deferred from v1. Requires an async fetch pipeline, timeout handling, and content sanitisation to do safely. Add in a post-v1 polish milestone. | ADR-002 |
| MCP server | Barbacane 1.0 serves no MCP endpoint, so agents reach Burst through the REST API. A small MCP server in Burst (read a channel, search, post), authenticated as a bot account, would serve agents without an in-app assistant, which stays out of scope. | ADR-014 |
| Call link button | Posts a link to a meeting on a configured service (Jitsi by default), in line with leaving calls to dedicated tools. | ADR-001 |
| SQLite backend for the all-in-one install | One container and one data file, with no database upgrades. Costs a second SQL dialect for every query, search on FTS5 instead of `tsvector`, and a migration to PostgreSQL for teams that grow; installs for several nodes still need PostgreSQL. Decide on the Milestone 13 footprint measurement and user feedback. | ADR-018 |
| Direct S3 storage backend | A third `Storage` variant signing S3 requests itself (SigV4), so a deployment storing files in S3 runs without the storage sidecar. | ADR-011 |
| RobustMQ broker | Rust-native alternative to PG LISTEN/NOTIFY when production-ready | ADR-004 |
| Barbacane websocket dispatcher | Could simplify WS proxying topology | NOTES |
| E2E encryption | Boundary consideration from ADR-002 | ADR-002 |
| Voice messages | Boundary consideration from ADR-002 | ADR-002 |
| Message scheduling | Boundary consideration from ADR-002 | ADR-002 |
| Federation / protocol bridges | Boundary consideration from ADR-002 | ADR-002 |
| i18n | English only in v1, add when community demand exists | ADR-013 |
| Shared UI component library | Extract `@barbacane/ui` when duplication justifies it | ADR-013 |
| OpenSpec evaluation | Evaluate for spec-driven implementation planning; deferred — revisit when workflow pain justifies it | — |
| Message buttons | A subset of Slack's interactive messages: buttons whose click Burst posts to the integration, for confirmations such as approving a production job. Decide once slash commands ship, on demand. | ADR-007 |

---

## Out of Scope

Per [ADR-001](adr/001-project-vision-and-scope.md) and [ADR-002](adr/002-core-feature-set.md):

| Item | Reason |
|------|--------|
| Video/audio calls | Not a messaging concern — use dedicated tools (Jitsi, Meet) |
| Plugin marketplace | Platform creep — the exact problem Burst was created to avoid |
| Omnichannel inbox | CRM territory, not team messaging |
| AI assistants / copilot | Adds complexity and cloud dependencies |
| Email integration | Different communication medium |
| Task management | Use dedicated tools (Linear, Jira) |
| CRM features | Out of scope entirely |
| Runbooks and playbooks | Workflow automation, the platform creep [ADR-016](adr/016-competitive-position-reassessment.md) describes. Keep the handbook in a wiki or a Git repository, linked from a pinned message; run procedures through slash commands |
| Slack Web API emulation | Burst matches the integration points a tool configures by URL: incoming webhooks and slash commands. Bots that call Slack's API (`chat.postMessage` and the rest) move to Burst's REST API |
| Serverless platforms (Vercel, Netlify, AWS Lambda) | Burst holds WebSocket connections and a PostgreSQL `LISTEN` connection open for hours, runs background workers, and counts rate limits in memory. A serverless function closes its connections at its maximum duration and keeps counters per instance. One-click deploys target container platforms (Milestone 14) |
