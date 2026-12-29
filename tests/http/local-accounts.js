/**
 * Burst accounts through the gateway, with Burst as the gateway's issuer.
 *
 * The gateway's `oidc-auth` verifies the access tokens Burst signs, from
 * Burst's discovery document and JWKS, and its ACL reads their `groups` claim.
 *
 * Prerequisites:
 *   Burst in trusted-headers mode, with an admin created by `burst admin create`
 *   A gateway in front of it started with:
 *     BURST_OIDC_ISSUER_URL=<Burst's address, as the gateway reaches it>
 *     BURST_OIDC_ISSUER_OVERRIDE=urn:burst
 *     BURST_OIDC_GROUPS_CLAIM=groups
 *
 * Usage:
 *   k6 run -e GATEWAY_URL=http://localhost:8082 -e USERNAME=root -e PASSWORD=... \
 *     tests/http/local-accounts.js
 */

import http from "k6/http";
import { check, group } from "k6";

const GATEWAY = __ENV.GATEWAY_URL || "http://localhost:8082";
const USERNAME = __ENV.USERNAME || "root";
const PASSWORD = __ENV.PASSWORD;
const ISSUER = __ENV.ISSUER || "urn:burst";

export const options = {
  vus: 1,
  iterations: 1,
  thresholds: {
    checks: ["rate==1.0"],
  },
};

const json = { headers: { "Content-Type": "application/json", Accept: "application/json" } };

function bearer(token) {
  return { headers: { Authorization: `Bearer ${token}`, Accept: "application/json" } };
}

function post(path, body) {
  return http.post(`${GATEWAY}${path}`, JSON.stringify(body), json);
}

export default function () {
  if (!PASSWORD) {
    throw new Error("set PASSWORD to the admin's password");
  }

  group("Issuer documents through the gateway", () => {
    const discovery = http.get(`${GATEWAY}/.well-known/openid-configuration`);
    check(discovery, {
      "Discovery → 200": (r) => r.status === 200,
      "Discovery names the issuer": (r) => r.json("issuer") === ISSUER,
    });
    const keys = http.get(`${GATEWAY}/.well-known/jwks.json`);
    check(keys, {
      "JWKS → 200": (r) => r.status === 200,
      "JWKS holds an ES256 key": (r) => (r.json("keys") || []).some((k) => k.alg === "ES256"),
    });
  });

  let session;
  group("Sign in", () => {
    const wrong = post("/api/auth/login", { username: USERNAME, password: "not the password" });
    check(wrong, { "Wrong password → 401": (r) => r.status === 401 });

    const res = post("/api/auth/login", { username: USERNAME, password: PASSWORD });
    check(res, {
      "Sign in → 200": (r) => r.status === 200,
      "Tokens are not stored": (r) => r.headers["Cache-Control"] === "no-store",
    });
    session = res.json();
  });

  group("Burst's token passes the gateway", () => {
    const me = http.get(`${GATEWAY}/api/users/me`, bearer(session.accessToken));
    check(me, {
      "Me → 200": (r) => r.status === 200,
      "Me is the admin who signed in": (r) =>
        r.json("username") === USERNAME && r.json("role") === "admin",
    });
    // The gateway's ACL lets only the admin group in, read from `groups`.
    const users = http.get(`${GATEWAY}/api/admin/users`, bearer(session.accessToken));
    check(users, { "Admin route → 200": (r) => r.status === 200 });

    const none = http.get(`${GATEWAY}/api/users/me`);
    check(none, { "No token → 401": (r) => r.status === 401 });
  });

  group("Refresh and sign out", () => {
    const refreshed = post("/api/auth/refresh", { refreshToken: session.refreshToken });
    check(refreshed, { "Refresh → 200": (r) => r.status === 200 });
    const next = refreshed.json();
    const me = http.get(`${GATEWAY}/api/users/me`, bearer(next.accessToken));
    check(me, { "Refreshed token → 200": (r) => r.status === 200 });

    const out = post("/api/auth/logout", { refreshToken: next.refreshToken });
    check(out, { "Sign out → 204": (r) => r.status === 204 });
    // The gateway still verifies the token's signature; Burst refuses it,
    // since its session has ended.
    const after = http.get(`${GATEWAY}/api/users/me`, bearer(next.accessToken));
    check(after, { "Token of an ended session → 401": (r) => r.status === 401 });
  });
}
