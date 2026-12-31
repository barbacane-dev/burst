# ADR-020: Roles Decided by Burst

**Status:** Accepted
**Date:** 2026-12-31

## Context

A user's role (`admin`, `integrator` or `member`) comes from two places: the groups the identity provider sends, where a group named `admin` or `integrator` gives that role, and the admin panel, whose choice stands while the provider says nothing about groups ([ADR-006](006-authentication-and-authorization.md)).

The gateway also checked roles: 49 operations carried an `acl` middleware allowing `admin`, or `admin` and `integrator`, read from the token's groups. The backend checks the same operations with its `AdminUser` and `IntegrationUser` extractors, which [ADR-014](014-gateway-optional-deployment.md) made authoritative, the gateway copy being defence in depth.

The two checks read different things, so they disagree:

- A user made admin in the admin panel holds the role in Burst, but their token carries no `admin` group: the gateway refuses them every admin operation.
- An identity provider rarely has a group named `admin` for one application. Naming the groups that give each role (`auth.admin_groups`, `auth.integrator_groups`) is the natural setting, but the gateway's list is compiled into the artifact from the spec and cannot follow it.

The gateway cannot know a role that Burst stores, so its copy of the check can only follow the stored role by accident.

## Decision

**Burst decides roles, once.** The role of an identity from the provider comes from the groups named by `auth.admin_groups` (default `admin`) and `auth.integrator_groups` (default `integrator`); anything else gives `member`, and an identity saying nothing about groups keeps the stored role. The backend extractors are the only role check on an operation.

**The gateway does not check roles.** The `acl` middlewares are removed from the spec, and the plugin from the gateway manifest. The gateway keeps what it alone does: token validation, rate limits, body limits, security headers and request validation against the spec.

**The spec still says who may call an operation.** Each role-gated operation carries `x-burst-roles`, the roles that may call it. It documents the API and drives a test: every operation that lists roles answers a caller holding none of them 403 in Burst, so an operation whose handler lacks its extractor fails CI.

## Consequences

- A role set in the admin panel works through the gateway, and an install can map its provider's existing groups to Burst's roles.
- A request to an admin operation from a non-admin reaches Burst before it is refused. It is authenticated, rate-limited and validated first, and the refusal is the same 403.
- The protection against a missing extractor moves from a second check at the edge to a test over every role-gated operation. The test reads the spec, so a new role-gated operation is covered once the spec lists its roles.
- `x-burst-roles` must be kept with the handlers: an operation listed with the wrong roles fails the test, and one gated in Burst but not listed in the spec is undocumented, not unprotected.
