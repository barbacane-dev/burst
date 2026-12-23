# ADR-018: The All-in-One Image as the Default Install

**Status:** Accepted
**Date:** 2026-12-23

## Context

[ADR-014](014-gateway-optional-deployment.md) defined two deployment tiers. In the standalone tier, Burst runs with PostgreSQL and no gateway, and applies the edge concerns itself: token validation, CORS, request body limits, security headers as Axum layers, and a single-node rate limiter. The gateway tier puts Barbacane in front.

Part of the standalone tier shipped in Burst 0.3.0: OIDC token validation in Burst, `?access_token=` on `/ws`, the web client served by the binary, and `auth.mode` with trusted proxies.

Building the rest gives every edge protection two owners. Rate limits, body limits and response headers are declared in the spec for the gateway, and Burst would carry its own copies, configured separately, defaulted to match, and compared by a contract test that runs the smoke suite through both. A setting changed in one place and not the other is a gap in one tier only.

The all-in-one image already runs Barbacane and Burst in one container. It also needs RustFS, which holds the web client's files and the uploads, so the install is three services plus an identity provider. The footprint argument for the standalone tier ([ADR-014](014-gateway-optional-deployment.md), [ADR-016](016-competitive-position-reassessment.md)) is about how many things an operator runs and how much memory they take. The all-in-one image meets it once RustFS is optional.

## Decision

### The default install

The all-in-one image plus PostgreSQL is the default install: one container running Barbacane and Burst, and the database. The multi-service compose file and the Helm chart are the installs for several nodes. Every supported deployment has Barbacane in front of Burst.

The all-in-one image serves the web client through Burst: the gateway routes the client's paths to Burst's web router, and the image no longer uploads the client to S3. Files go to a local volume by default; S3 through the storage sidecar remains available. RustFS is optional.

PostgreSQL is the only database. The install pins its major version and documents backup, restore and the upgrade from one major version to the next. A SQLite backend would remove the second service, at the cost of a second SQL dialect for every query, while installs for several nodes still need PostgreSQL; it is a future consideration, decided on the footprint measurement and user feedback.

### Who owns which protection

The gateway owns HTTP and WebSocket edge security, declared in the spec: token validation for the requests it admits, response security headers, request body limits, CORS, request rate limits and the WAF. Burst does not reimplement them.

Burst keeps the protections that depend on its own data: authorization (roles, membership, the admin and integration extractors), per-file and per-message limits, webhook token checks, and, with local accounts, password hashing and login throttling per account.

### Burst without the gateway

Burst's `oidc` authentication mode stays. It validates tokens when Burst runs without the gateway, for development and on trusted networks. That setup has no request rate limits, no request body limit beyond Burst's own per-file limits, and no security headers, and the documentation says so. It is not a production deployment.

## Consequences

- **[ADR-014](014-gateway-optional-deployment.md):** the standalone tier is withdrawn: the edge concerns as Axum layers, the single-node rate limiter and the contract test that runs the smoke suite twice. The authentication mode, the trusted-proxies requirement and Burst's OIDC validation remain.
- **[ADR-015](015-local-accounts.md):** login throttling per client address is a gateway rate limit on `/api/auth/login`; throttling per account stays in Burst. Local accounts still remove the identity provider from the default install, with the gateway's `oidc-auth` trusting Burst as issuer. An external identity provider and local accounts at once need several trusted issuers in `oidc-auth` ([barbacane#497](https://github.com/barbacane-dev/barbacane/issues/497)).
- **[ADR-016](016-competitive-position-reassessment.md):** the footprint comparison measures the all-in-one install, the container and PostgreSQL, against Zulip.
- **Bots:** every deployment authenticates bots at the gateway, so the API keys Burst issues need the gateway support in Milestone 14 ([barbacane#587](https://github.com/barbacane-dev/barbacane/issues/587) and an introspection endpoint) before they work in production.
- **Release coupling:** Burst's images bundle a Barbacane release, and a Barbacane release that breaks them is a Burst CI failure. Burst releases that ship a gateway fix wait for that Barbacane release.
- **Gateway gaps are Burst gaps:** Barbacane sets `X-Frame-Options` and `X-Content-Type-Options` on its responses; `Referrer-Policy` and `Permissions-Policy` need gateway configuration. The incoming webhook endpoint's rate limit is a gateway setting in the spec.
- **CI:** the all-in-one image is the default install, so CI builds it and runs the smoke suite against it, as it does for the Helm chart.
