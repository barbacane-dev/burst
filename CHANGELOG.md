# Changelog

All notable changes to Burst are documented in this file. From 0.2.0 on, each
release's section is written by release-please from the conventional commits
it contains; earlier sections follow [Keep a Changelog](https://keepachangelog.com/).

## [0.6.1](https://github.com/barbacane-dev/burst/compare/v0.6.0...v0.6.1) (2026-12-31)


### Bug Fixes

* **ui:** complete lists load in pages of 200, the most the API gives ([#147](https://github.com/barbacane-dev/burst/issues/147)) ([e065750](https://github.com/barbacane-dev/burst/commit/e0657500f7243f7ec6f97638d7b354717c47c2f6)), refs [#143](https://github.com/barbacane-dev/burst/issues/143)

## [0.6.0](https://github.com/barbacane-dev/burst/compare/v0.5.0...v0.6.0) (2026-12-31)


### Features

* **push:** web push to members' browsers when no client of theirs is in use ([#127](https://github.com/barbacane-dev/burst/issues/127)) ([3d68f53](https://github.com/barbacane-dev/burst/commit/3d68f53a2552d924166cf557d47b1a528073c1fb))
* **ui:** edit and delete messages, channel settings, private channels ([0212982](https://github.com/barbacane-dev/burst/commit/02129825a36553a652e51b14d4a07c1cc228095c))
* **ui:** installable web app, with a prompt for new versions ([#126](https://github.com/barbacane-dev/burst/issues/126)) ([e2d48fb](https://github.com/barbacane-dev/burst/commit/e2d48fb83546017ab6b2018326a9f024337e8326))
* **ui:** turn on push notifications per device, and report activity ([#129](https://github.com/barbacane-dev/burst/issues/129)) ([9b8455a](https://github.com/barbacane-dev/burst/commit/9b8455a07372f87e9a9962c244506745aed79248))
* **users:** change your profile picture ([4e81c0d](https://github.com/barbacane-dev/burst/commit/4e81c0d1743f406a82526294fe6bd22b79d3f273))


### Bug Fixes

* **channels:** a rename reaches members at once, and an empty topic clears ([0212982](https://github.com/barbacane-dev/burst/commit/02129825a36553a652e51b14d4a07c1cc228095c))
* **channels:** joining a public channel from the web client answered 400 ([#130](https://github.com/barbacane-dev/burst/issues/130)) ([d8903a0](https://github.com/barbacane-dev/burst/commit/d8903a0c4261c924c8887c27e99346aaf5c8b65b))
* **docker:** the all-in-one image's own settings keep WebSockets working ([0212982](https://github.com/barbacane-dev/burst/commit/02129825a36553a652e51b14d4a07c1cc228095c))
* **mentions:** a username with a hyphen can be mentioned ([850000b](https://github.com/barbacane-dev/burst/commit/850000b159d2ade2d5100c1d3308406934c9d0c3))
* **search:** snippets are escaped text with marked matches, without Markdown ([#137](https://github.com/barbacane-dev/burst/issues/137)) ([4069e4e](https://github.com/barbacane-dev/burst/commit/4069e4ed28c47807b70eec38d349eb552b02662e))
* **security:** a Content-Security-Policy on every response ([#138](https://github.com/barbacane-dev/burst/issues/138)) ([3ce5657](https://github.com/barbacane-dev/burst/commit/3ce565746f9fb0a9ba81b3bfbe4b6e31e0c492a0))
* **ui:** a new display name shows at once in the sidebar ([850000b](https://github.com/barbacane-dev/burst/commit/850000b159d2ade2d5100c1d3308406934c9d0c3))
* **ui:** a phone layout: the channel list as home screen, and what opens from it full width ([#136](https://github.com/barbacane-dev/burst/issues/136)) ([982bee4](https://github.com/barbacane-dev/burst/commit/982bee40b25d8f0ce414b24b622471f3d0f3f59e))
* **ui:** archiving a channel shows at once ([850000b](https://github.com/barbacane-dev/burst/commit/850000b159d2ade2d5100c1d3308406934c9d0c3))
* **ui:** leaving a channel stops asking for its members; dialogs and fields are named ([850000b](https://github.com/barbacane-dev/burst/commit/850000b159d2ade2d5100c1d3308406934c9d0c3))
* **ui:** members and pinned panels open over a thread ([0212982](https://github.com/barbacane-dev/burst/commit/02129825a36553a652e51b14d4a07c1cc228095c))


### Performance Improvements

* **ui:** incoming messages refresh the channel list at most every two seconds ([4e81c0d](https://github.com/barbacane-dev/burst/commit/4e81c0d1743f406a82526294fe6bd22b79d3f273))

## [0.5.0](https://github.com/barbacane-dev/burst/compare/v0.4.0...v0.5.0) (2026-12-30)


### Features

* **auth:** users change their own password, which ends their other sessions ([#124](https://github.com/barbacane-dev/burst/issues/124)) ([d199899](https://github.com/barbacane-dev/burst/commit/d19989925e1c582b1e8ee7133596138b019ffb10))


### Bug Fixes

* **auth:** a replaced refresh token presented again within a minute gets the same new one ([#123](https://github.com/barbacane-dev/burst/issues/123)) ([38b694f](https://github.com/barbacane-dev/burst/commit/38b694fcc1aabee64bc6a1d9fd0043d3f156a045))
* **auth:** failed sign-ins count per account, and a known device is not locked out ([#122](https://github.com/barbacane-dev/burst/issues/122)) ([cc70e15](https://github.com/barbacane-dev/burst/commit/cc70e150c4b78b3c8388eea585a83f8ea3141740))
* **auth:** no username can shadow an email sign-in, and email addresses are checked ([#121](https://github.com/barbacane-dev/burst/issues/121)) ([1d8723e](https://github.com/barbacane-dev/burst/commit/1d8723e02c5736783848571bac14e7f8d46d77cc))
* **auth:** the refresh cookie takes the __Host- prefix ([#120](https://github.com/barbacane-dev/burst/issues/120)) ([4724081](https://github.com/barbacane-dev/burst/commit/47240812fa62de5ed7595c77378a81fc6c01eecf))

## [0.4.0](https://github.com/barbacane-dev/burst/compare/v0.3.1...v0.4.0) (2026-12-30)


### ⚠ BREAKING CHANGES

* **docker:** the all-in-one image and docker/docker-compose.all-in-one.yaml keep files on a volume, not in RustFS. An install with its files in RustFS keeps them by adding `-f docker/docker-compose.all-in-one.s3.yaml` to its compose command; moving them to the volume is not automatic.

### Features

* **auth:** an admin creates an account with a password ([#116](https://github.com/barbacane-dev/burst/issues/116)) ([bdad1d2](https://github.com/barbacane-dev/burst/commit/bdad1d2476f896bcced0afacd6ad5fbd5cca5bbb))
* **auth:** an admin resets a password; deactivation ends sessions for good ([#106](https://github.com/barbacane-dev/burst/issues/106)) ([800b4d9](https://github.com/barbacane-dev/burst/commit/800b4d9111c9ddaeee35a232849331f7b40c7540))
* **auth:** browsers keep the refresh token in an HttpOnly cookie ([#104](https://github.com/barbacane-dev/burst/issues/104)) ([baf827c](https://github.com/barbacane-dev/burst/commit/baf827c4617d1eaf6d87a63be6d205d22cfb91cf))
* **auth:** create the first admin, from the API or the command line ([#101](https://github.com/barbacane-dev/burst/issues/101)) ([26b5c37](https://github.com/barbacane-dev/burst/commit/26b5c37c6a915cd3637fa5f5a8f2bf9f27e051b2))
* **auth:** invitations, and open registration as a setting ([#108](https://github.com/barbacane-dev/burst/issues/108)) ([1b626bd](https://github.com/barbacane-dev/burst/commit/1b626bd4f3d9c5c2049449921abbd80a46aceceb))
* **auth:** sign in with a Burst account ([#100](https://github.com/barbacane-dev/burst/issues/100)) ([7fa48c7](https://github.com/barbacane-dev/burst/commit/7fa48c747bb3a3e8ead2843b05102bccf226c00c))
* **auth:** the gateway verifies Burst's tokens with Burst as its issuer ([#103](https://github.com/barbacane-dev/burst/issues/103)) ([c05bd69](https://github.com/barbacane-dev/burst/commit/c05bd69c25d1aefb1ac9ffa05f81916296b6a902))
* **docker:** back up and restore the all-in-one install with one command each ([#91](https://github.com/barbacane-dev/burst/issues/91)) ([d32c554](https://github.com/barbacane-dev/burst/commit/d32c554fec586e96e92762ee718f50f0ad92b2ab))
* **docker:** the all-in-one image serves HTTPS when given a certificate ([#114](https://github.com/barbacane-dev/burst/issues/114)) ([02bcc31](https://github.com/barbacane-dev/burst/commit/02bcc31d6959735043324df30f516c48cdc8668d))
* **docker:** the all-in-one image serves the web client through Burst ([#82](https://github.com/barbacane-dev/burst/issues/82)) ([b132c3d](https://github.com/barbacane-dev/burst/commit/b132c3d1ca93ec078bdc6fd3858fb6329f8ba084))
* **docker:** the all-in-one image signs people in with Burst accounts unless an identity provider is set ([#115](https://github.com/barbacane-dev/burst/issues/115)) ([10de3c5](https://github.com/barbacane-dev/burst/commit/10de3c5cd8360495ff47c22dc0567e34f9b84a20))
* **docker:** the all-in-one install is two services, with files on a volume ([5b84d54](https://github.com/barbacane-dev/burst/commit/5b84d54c6811e45f4485a73b1a5b9e09a5d6264e))
* **ui:** join from an invitation, invitations and password resets in the admin panel ([#109](https://github.com/barbacane-dev/burst/issues/109)) ([14e389b](https://github.com/barbacane-dev/burst/commit/14e389b18aafde94ac3c516265be5d333ec8b3fc))
* **ui:** sign in with a Burst account, and set up a new instance ([#105](https://github.com/barbacane-dev/burst/issues/105)) ([7cb7bae](https://github.com/barbacane-dev/burst/commit/7cb7bae6d9fee1e0e8979ca2c313b1889b3eadae))
* **uploads:** one limit per message, which every install's gateway follows ([#88](https://github.com/barbacane-dev/burst/issues/88)) ([3b3cec3](https://github.com/barbacane-dev/burst/commit/3b3cec36082740cd0898bf6ca9e78470e9247296))


### Bug Fixes

* **auth:** sign-ins made at once neither skip the throttle nor exhaust memory ([#117](https://github.com/barbacane-dev/burst/issues/117)) ([067e598](https://github.com/barbacane-dev/burst/commit/067e5983a03dabc6fb4090dfa2558def41c7915d))
* **ws:** a socket closes once its session ends or its user is deactivated ([#119](https://github.com/barbacane-dev/burst/issues/119)) ([f1ddb60](https://github.com/barbacane-dev/burst/commit/f1ddb60027e6cb6a11be5383ac40e4d85c5a1e3f))

## [0.3.1](https://github.com/barbacane-dev/burst/compare/v0.3.0...v0.3.1) (2026-12-29)


### Bug Fixes

* **api:** the channel list and the audit log take a page size ([#97](https://github.com/barbacane-dev/burst/issues/97)) ([b6544f3](https://github.com/barbacane-dev/burst/commit/b6544f3731ded4e1a27817c6650af25066f26764))
* **docker:** fresh compose installs start and store files ([#81](https://github.com/barbacane-dev/burst/issues/81)) ([6b4a163](https://github.com/barbacane-dev/burst/commit/6b4a16358b63a66eb9bbec632cdfc496d836c984))
* **docker:** the compose installs give the web client its sign-in settings ([#92](https://github.com/barbacane-dev/burst/issues/92)) ([8cccbc1](https://github.com/barbacane-dev/burst/commit/8cccbc1c1ed9ad1cad34cfe5f44c04c235cd46d7))
* **docker:** the compose installs pull the released images ([#93](https://github.com/barbacane-dev/burst/issues/93)) ([126243a](https://github.com/barbacane-dev/burst/commit/126243abd47305980dc53d81860033997e1ad593))
* **docker:** the web image sends its security headers on the client's files ([#73](https://github.com/barbacane-dev/burst/issues/73)) ([7782986](https://github.com/barbacane-dev/burst/commit/778298629a4d8ae69cf5906fd21cb73c67624e40))
* **exports:** an export Burst finishes can be downloaded through the gateway ([#96](https://github.com/barbacane-dev/burst/issues/96)) ([2aa6bc9](https://github.com/barbacane-dev/burst/commit/2aa6bc9a07e87ec386bd7747b7a3d1f35aa04a63))
* **gateway:** rate limit on the incoming webhook endpoint ([#78](https://github.com/barbacane-dev/burst/issues/78)) ([735ad8b](https://github.com/barbacane-dev/burst/commit/735ad8bd611bba2cee3bf9f5400c2a8b8f3e9240))
* **gateway:** Referrer-Policy and Permissions-Policy on every response ([#80](https://github.com/barbacane-dev/burst/issues/80)) ([121605c](https://github.com/barbacane-dev/burst/commit/121605c3d1c6a5e3f3cf4302484c878cc7b8308d))
* **server:** uploads stop reading at their size limit and answer 413 ([#77](https://github.com/barbacane-dev/burst/issues/77)) ([b018ea2](https://github.com/barbacane-dev/burst/commit/b018ea2c3126f395976e8c87a7deedb798e1aeea))
* **spec:** clear vacuum's warnings, and refuse unknown request members ([#71](https://github.com/barbacane-dev/burst/issues/71)) ([74a1d07](https://github.com/barbacane-dev/burst/commit/74a1d07ffefb8dac84257d2381af11d9ddd3f983))
* **spec:** multi-line messages, file-only messages and user list paging behind the gateway ([#70](https://github.com/barbacane-dev/burst/issues/70)) ([144a761](https://github.com/barbacane-dev/burst/commit/144a761d09fd6f3100f491811bd8044b16058029))
* **ui:** the sidebar, user lookups and admin lists read every page ([#98](https://github.com/barbacane-dev/burst/issues/98)) ([3f1e634](https://github.com/barbacane-dev/burst/commit/3f1e634c56411c81933227cd5783c6e2ac1b9b29))


### Dependencies

* Barbacane 1.0.1 ([#95](https://github.com/barbacane-dev/burst/issues/95)) ([fb08772](https://github.com/barbacane-dev/burst/commit/fb0877246f9c6ad2796ac2b2ac5eef61ed2b4748))

## [0.3.0](https://github.com/barbacane-dev/burst/compare/v0.2.0...v0.3.0) (2026-12-22)


### ⚠ BREAKING CHANGES

* **auth:** `oidc` is the default auth mode, as ADR-014 specifies. A deployment behind Barbacane must set BURST_AUTH_MODE=trusted-headers (or auth.mode); without it Burst refuses to start and says so. The Helm chart, both compose files, the dev config and the CI smoke config set it.
* **license:** Burst is distributed under the Apache License 2.0 instead of the GNU AGPLv3. The commercial license no longer applies.

### Features

* **api:** admin reads and member management for declarative clients ([#48](https://github.com/barbacane-dev/burst/issues/48)) ([9379b49](https://github.com/barbacane-dev/burst/commit/9379b49f2c914ea5106f4a72d824f9f3b9c2fa70))
* **auth:** API keys for bots, checked by Burst in either mode ([#50](https://github.com/barbacane-dev/burst/issues/50)) ([3408443](https://github.com/barbacane-dev/burst/commit/34084437a1a09ae1817ecb7aca9e1a6e411b68fa))
* **auth:** verify OIDC bearer tokens in Burst for the standalone tier ([#41](https://github.com/barbacane-dev/burst/issues/41)) ([f388a0c](https://github.com/barbacane-dev/burst/commit/f388a0c6bfaf9418dfa77193ab7681173b921f20))
* **channels:** group bindings, and the admin UI for keys and bound memberships ([#51](https://github.com/barbacane-dev/burst/issues/51)) ([27d66ff](https://github.com/barbacane-dev/burst/commit/27d66ffbe728ebce720f64c81726b8b64be2005e))
* **spec:** mark manageable resources with x-burst-resource ([#49](https://github.com/barbacane-dev/burst/issues/49)) ([64954f7](https://github.com/barbacane-dev/burst/commit/64954f7b2ddb18089d5de4deea29c9bfda3e37e9))
* **web:** serve the web client and /env.js from the binary ([#42](https://github.com/barbacane-dev/burst/issues/42)) ([fdbb303](https://github.com/barbacane-dev/burst/commit/fdbb3036ed1af1fd6a764c7ff8fc791fecd486a7))


### Bug Fixes

* **api:** describe every spec property and lint for it; lowercase bot usernames ([#58](https://github.com/barbacane-dev/burst/issues/58)) ([33e8693](https://github.com/barbacane-dev/burst/commit/33e8693d55d813dd32701b9b2c4816e7b3083509))
* **deps:** clear the advisory backlog so audit gates merges again ([#44](https://github.com/barbacane-dev/burst/issues/44)) ([9674fe2](https://github.com/barbacane-dev/burst/commit/9674fe276ee420fa2c910c378aad36af9e76f1ee))
* **deps:** update the TLS and URL crates past their advisories ([9df689a](https://github.com/barbacane-dev/burst/commit/9df689ae09b5416f27c67aa9296c1809e526114c))
* **ui:** show dnd indicator in member list ([7f4eaaa](https://github.com/barbacane-dev/burst/commit/7f4eaaab633a50caf48589697002d57498d54997))


### Dependencies

* move to Barbacane 1.0.0 ([#61](https://github.com/barbacane-dev/burst/issues/61)) ([5b255dc](https://github.com/barbacane-dev/burst/commit/5b255dcb97c6da360e9929ee32ffdf85d79c9438))


### Miscellaneous Chores

* **license:** relicense Burst under Apache-2.0 ([2e250f9](https://github.com/barbacane-dev/burst/commit/2e250f9717cd7336ceabf951376bbbe10c5977b1))

## [0.2.0](https://github.com/barbacane-dev/burst/compare/v0.1.1...v0.2.0) (2026-09-29)


### Bug Fixes

* **ui:** show custom emojis as images in reactions and message text ([#11](https://github.com/barbacane-dev/burst/issues/11)) ([349da05](https://github.com/barbacane-dev/burst/commit/349da05cf1b5ecede3eccd22a11eda7d3d50c1d3))


### Continuous Integration

* release with release-please ([da04481](https://github.com/barbacane-dev/burst/commit/da04481e6b62ccb40dcb0fa215124054d5f827c8))

## [0.1.1] - 2026-09-28

Custom emoji images load, and an API path no operation matches is a 404 rather than an SPA lookup. Chart 0.1.3.

### Fixed
- Custom emoji images load. A custom emoji's image was stored, but no route served it: the UI asked for `/api/attachments/emojis/<id>.<ext>`, which matched no operation and fell through to the SPA route. `GET /api/emojis/{emojiId}/image` serves it to any signed-in user (with `nosniff` and a sandboxing CSP, since SVG is accepted), and a CustomEmoji's `imageUrl` is that path. Deleting an emoji also deletes its image.
- A GET on an `/api/` path that no operation matches answers 404 with a problem document, instead of being looked up as an SPA file.

## [0.1.0] - 2026-09-28

The v1.0 scope: people and roles in channels, mentions that reach who they address, search filters, custom status, do not disturb and an admin data export. Burst also installs on Kubernetes with a Helm chart routed by the Gateway API, and runs on Barbacane 0.12.2.

### Added
- **Kubernetes**: a Helm chart (`deploy/helm/burst`, published to `oci://ghcr.io/barbacane-dev/charts/burst`) with the Barbacane gateway, the web image, PostgreSQL or an existing database, local or S3 storage, a Gateway API `HTTPRoute`, a NetworkPolicy and an optional ServiceMonitor. It needs Kubernetes 1.30 or later. The `burst-gateway` image carries Barbacane with the compiled artifacts. (#140, #146)
- **Channels**: add people to a channel; guests and moderators get the rights their role names; a members panel to add people, appoint moderators, leave and archive. (#130, #131)
- **Mentions**: `@channel` and `@here` reach the members they address, and notifications follow each member's preference. (#127, #129)
- **Search**: filters by author, date range and attachment, search by file name, and pages that follow relevance instead of skipping or repeating results. (#132)
- **Custom status** with an emoji and an expiry, shown live in messages and the member list. (#134)
- **Do not disturb**, with a snooze and weekly quiet hours. (#135)
- **Data export**: an admin export of messages and files, run as a background job. (#136)
- **Display size** setting, from Large to Dense. (#138)

### Changed
- Runs on Barbacane 0.12.2 (from 0.6.3): plugin manifests, the standalone image, CI and the Makefile. The gateway forwards only the request headers an operation declares, so `specs/burst-s3.yaml` declares the `X-Storage-Key` scheme and `specs/burst-api.yaml` the incoming-webhook bearer scheme. (#98, #101, #137, #141)
- Gateway processes run with `BARBACANE_ALLOW_INTERNAL_EGRESS=true`, since every Burst upstream is a private address.
- The server believes the identity headers only from a trusted peer (`auth.trusted_proxies`). (#103)
- Every documented `BURST_*` variable is read, the event broker included. (#139)
- The web and all-in-one images build the UI on Node 24.

### Fixed
- File uploads larger than about 750 KB are stored instead of failing with 500 (Barbacane 0.12.2 hashes the body on the host).
- The storage gateway accepts any file type.
- First-login provisioning is idempotent, and the groups re-sync no longer undoes a role an admin set. (#105, #112)
- The Docker images generate a valid `env.js` and never pass the gateway an empty issuer override.
- The sidebar footer lines up with the message composer.

## [0.0.7] - 2026-04-08

### Changed
- `groups_claim` in OIDC config is now configurable via `BURST_OIDC_GROUPS_CLAIM` env var (was hardcoded to `roles`)
- Defaults to `roles` for backwards compatibility; set to `groups` for Authelia or any provider-specific claim name
- OIDC docs updated with Authelia setup guide and provider comparison table

### Fixed
- Release workflow: reverted `action-gh-release` from v3 to v2 (v3 tag does not exist)

### Dependencies
- vite 8.0.2 → 8.0.7
- react-router-dom 7.13.2 → 7.14.0
- tokio 1.50.0 → 1.51.0
- @playwright/test 1.58.2 → 1.59.1
- jsdom 29.0.1 → 29.0.2
- vitest 4.1.1 → 4.1.3
- react-virtuoso 4.18.3 → 4.18.4
- @tanstack/react-query 5.95.2 → 5.96.2
- toml 1.1.0 → 1.1.2

## [0.0.6] - 2026-04-08

### Added
- Incoming webhooks — external systems can post messages to channels via `POST /api/webhooks/{id}/trigger` with bearer token auth (bypasses OIDC)
- Outgoing webhooks — channel events delivered to external URLs with HMAC-SHA256 signing (`X-Burst-Signature`), retry with exponential backoff
- Webhook CRUD endpoints — create, list, get, update, delete, regenerate token (channel-scoped)
- Bot user accounts — `POST /api/admin/bots` creates users with `is_bot=true`, credentials managed by Barbacane `apikey-auth` plugin
- `integrator` role — can manage webhooks and bots without full admin access
- `IntegrationUser` extractor — accepts `admin` or `integrator` roles for integration management endpoints
- Admin panel: Webhooks tab — list all webhooks, create form with channel selector, kind/status display, trigger URL for incoming
- Admin panel: Bots tab — list bots, create form, deactivate
- Integrator mock user (ivy) in dev OIDC server for local testing
- Webhook integration tests (13 tests), bot integration tests (7 tests)
- Webhook/bot E2E tests (6 Playwright tests): tab visibility, webhook creation, trigger delivery, bot creation
- Webhook/bot smoke tests (20 k6 checks): full CRUD, trigger auth, permission checks, bot lifecycle
- Frontend unit tests (6 Vitest tests): tab filtering, webhook list, create form

### Changed
- Admin panel tabs filtered by role: integrators see only Webhooks and Bots; admins see all tabs
- Sidebar admin button visible to both `admin` and `integrator` roles
- Role enum extended: `admin`, `integrator`, `moderator`, `member`, `guest` (was 4 roles, now 5)
- `groups_claim` mapping recognizes `integrator` group from OIDC JWT
- Integration management endpoints use `acl: { allow: [admin, integrator] }` in OpenAPI spec
- `BURST_SPA_BUCKET` env var added to `.env` for local dev

### Fixed
- All-in-one Docker image crash on amd64: switched runtime base from `debian:bookworm-slim` (glibc 2.36) to `debian:trixie-slim` (glibc 2.40) to match CI-built binary (#62)

## [0.0.5] - 2026-04-07

### Added
- OIDC discovery — resolve authorize/token endpoints from `.well-known/openid-configuration` (works with any provider)
- PKCE (S256) for secure public client authentication
- JIT user provisioning maps `preferred_username`, `name`, `email` from OIDC claims
- Role mapping from `x-auth-consumer-groups` header (`admin` group → admin role)
- Profile and role re-synced from OIDC claims on every authenticated request
- `LOGIN_LOCAL` env var to hide credentials form when SSO-only
- SPA catch-all route via Barbacane S3 dispatcher with `fallback_key: index.html`
- JIT provisioning integration tests (3 tests) and extractor unit tests (11 tests)

### Changed
- All-in-one image: removed nginx and s6-overlay, replaced with shell entrypoint (4 → 3 processes)
- All-in-one image: SPA served from RustFS via Barbacane S3 dispatcher (was nginx static files)
- All-in-one image: SPA uploaded to RustFS at container startup via `curl --aws-sigv4`
- Bumped Barbacane from v0.6.1 to v0.6.3
- Login button: generic "Sign in with SSO" (was Google-specific)
- Default OIDC scopes: `openid email profile groups` (added `groups`)
- Username set from `preferred_username` claim (was UUID `sub`)

### Removed
- nginx from all-in-one Docker image
- s6-overlay process supervisor from all-in-one Docker image
- Google-specific OIDC endpoint hardcoding

## [0.0.4] - 2026-04-03

### Added
- All-in-one Docker image (`burst-aio`) bundling nginx, Barbacane gateway, S3 sidecar, and Burst API in a single container via s6-overlay
- Runtime OIDC configuration for Docker images via `/env.js` injection — no rebuild needed to change OIDC provider
- OIDC frontend tests (7 tests covering runtime injection, precedence, and defaults)

### Changed
- All API routes now use explicit `/api` prefix end-to-end (spec, gateway, backend, proxy)
- Dispatch `path` overrides removed from OpenAPI spec (paths match end-to-end)
- nginx no longer strips `/api` prefix (direct pass-through to Barbacane)
- Vite dev proxy forwards `/api` requests as-is (no rewrite)
- Bumped Barbacane from v0.5.1 to v0.6.1
- CI: single build job shares artifacts (eliminates 3 redundant Rust compilations)
- CI: switched from `cargo-audit` to `cargo-deny` (instant startup vs 2 min compile)

## [0.0.3] - 2026-04-02

### Fixed
- Docker image: switched to distroless/cc-debian13 base (GLIBC 2.38 compat)
- Release workflow: continue on custom registry login failure
- Smoke test rate-limit scenario for 300 req/min quota

### Added
- nginx frontend Docker image (`burst-nginx`) in release workflow
- Docker image published to GHCR alongside custom registry
- E2E test isolation and rate limit bump to 300 req/min

## [0.0.2] - 2026-03-24

### Changed
- Docker image switched to distroless to fix CVEs
- Bumped OpenTelemetry crates from 0.27 to 0.31

### Fixed
- Broken frontend dependencies and lint errors

## [0.0.1] - 2026-03-24

### Changed
- Reuse pre-built binaries in Docker image build (faster CI)

## [0.0.0] - 2026-03-24

Initial release — full-featured team messaging app.

### Added
- Architecture decision records (ADR-001 through ADR-013)
- Core data model: users, channels, messages, reactions, attachments
- Channels and messages API
- Real-time WebSocket with PG LISTEN/NOTIFY
- Threads, reactions, and direct messages
- Spec-first gate: OpenAPI spec kept in sync, Vacuum linting, drift blocking
- Spec-sync tests to catch drift between Rust types and OpenAPI spec
- Full authentication delegation to Barbacane gateway (ADR-006)
- JIT user provisioning from external identity (`X-Auth-Consumer` header)
- Docker Compose dev environment (PostgreSQL + mock OAuth2 server)
- Barbacane gateway manifest and compilation targets in Makefile
- WebSocket routing through Barbacane `ws-upstream` dispatcher
- React/Vite/Tailwind frontend with TanStack Query
- File attachments: multipart upload, auth-guarded download, local FS storage with storage trait
- Full-text search: PG tsvector-based message search with channel scoping
- Barbacane Vacuum ruleset integration for OpenAPI linting
- k6 smoke tests (65 checks: auth, channels, messages, reactions, attachments, search, pagination, errors)
- Pin/unpin message endpoints with WebSocket events
- Channel archive/unarchive endpoints with read-only enforcement
- Per-channel notification preferences
- Admin endpoints: user management, channel management, audit log
- `@mention` parsing on message send with `message_mentions` persistence
- Dark mode with system theme detection
- Markdown rendering in messages (react-markdown + remark-gfm)
- Settings page: profile editing, theme selection, browser notification toggle
- Browser notifications for new messages when tab is unfocused
- Admin panel UI: user list with role/deactivation controls, channel management, audit log
- Pinned messages panel with pin/unpin from message hover actions
- Virtualised message list using react-virtuoso
- `@mention` autocomplete in message composer
- Accessibility: skip-to-content link, ARIA landmarks/roles/labels
- Gateway-level ACL on admin routes via `groups_claim` in oidc-auth plugin
- Backend integration tests: admin, pins, mentions, notifications, WS event buffer
- Playwright E2E tests: authentication, messaging, admin panel (13 tests)
- Mock OAuth configured with per-user role claims for dev/test
