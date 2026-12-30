/**
 * Burst accounts through the gateway, with Burst as the gateway's issuer.
 *
 * The gateway's `oidc-auth` verifies the access tokens Burst signs, from
 * Burst's discovery document and JWKS, and its ACL reads their `groups` claim.
 *
 * Prerequisites:
 *   Burst in trusted-headers mode, with an admin created by `burst admin create`,
 *   and `auth.local.secure_cookie` on (the default)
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

// The cookie is sent by hand, beside another one: k6's jar does not send a
// Secure cookie over plain HTTP, and the gateway must pass the header as a
// browser sends it. An empty jar per request keeps k6 from adding cookies of its own.
function withCookie(path, token) {
  return http.post(`${GATEWAY}${path}`, "{}", {
    headers: { ...json.headers, Cookie: `theme=dark; __Host-burst_refresh=${token}` },
    jar: new http.CookieJar(),
  });
}

function setCookie(res) {
  return res.headers["Set-Cookie"] || "";
}

function cookieToken(res) {
  const match = /^__Host-burst_refresh=(burst_rt_[0-9a-f]{64});/.exec(setCookie(res));
  return match ? match[1] : undefined;
}

function signInForCookie() {
  return http.post(
    `${GATEWAY}/api/auth/login`,
    JSON.stringify({ username: USERNAME, password: PASSWORD, refreshTokenCookie: true }),
    { ...json, jar: new http.CookieJar() },
  );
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

    // The gateway checks the body against the spec, which declares deviceToken.
    const fromDevice = post("/api/auth/login", {
      username: USERNAME,
      password: PASSWORD,
      deviceToken: session.deviceToken,
    });
    check(fromDevice, {
      "Sign in returns a device token": () => /^burst_dv_[0-9a-f]{112}$/.test(session.deviceToken || ""),
      "Sign in with the device token → 200": (r) => r.status === 200,
    });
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

  group("An admin creates an account", () => {
    const admin = {
      headers: { ...json.headers, Authorization: `Bearer ${session.accessToken}` },
    };
    const username = `member${Date.now()}`;
    const memberPassword = "a member passphrase";
    const created = http.post(
      `${GATEWAY}/api/admin/users`,
      JSON.stringify({ username, password: memberPassword, role: "member", displayName: "Smoke Member" }),
      admin,
    );
    check(created, {
      "Create user → 201": (r) => r.status === 201,
      "The account has its role": (r) => r.json("username") === username && r.json("role") === "member",
    });
    const unknown = http.post(
      `${GATEWAY}/api/admin/users`,
      JSON.stringify({ username: `${username}x`, password: memberPassword, isAdmin: true }),
      admin,
    );
    check(unknown, { "Create user with an unknown field → 400": (r) => r.status === 400 });

    const member = post("/api/auth/login", { username, password: memberPassword });
    check(member, { "The new account signs in → 200": (r) => r.status === 200 });
    const newPassword = "a changed member passphrase";
    const changed = http.put(
      `${GATEWAY}/api/users/me/password`,
      JSON.stringify({ currentPassword: memberPassword, newPassword }),
      { headers: { ...json.headers, Authorization: `Bearer ${member.json("accessToken")}` } },
    );
    check(changed, { "The member changes their password → 204": (r) => r.status === 204 });
    check(post("/api/auth/login", { username, password: newPassword }), {
      "The changed password signs in → 200": (r) => r.status === 200,
    });
    const refused = http.post(
      `${GATEWAY}/api/admin/users`,
      JSON.stringify({ username: `${username}y`, password: memberPassword }),
      { headers: { ...json.headers, Authorization: `Bearer ${member.json("accessToken")}` } },
    );
    check(refused, { "A member creating an account → 403": (r) => r.status === 403 });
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

  group("The refresh token as an HttpOnly cookie", () => {
    const signedIn = signInForCookie();
    const first = cookieToken(signedIn);
    check(signedIn, {
      "Cookie sign-in → 200": (r) => r.status === 200,
      "Cookie sign-in: no refresh token in the body": (r) => r.json("refreshToken") === undefined,
      "The cookie is HttpOnly, SameSite=Strict and Secure on /": (r) =>
        first !== undefined &&
        /; Path=\/;/.test(setCookie(r)) &&
        /; HttpOnly;/.test(setCookie(r)) &&
        /; SameSite=Strict; Secure$/.test(setCookie(r)),
    });

    const refreshed = withCookie("/api/auth/refresh", first);
    const second = cookieToken(refreshed);
    check(refreshed, {
      "Refresh by cookie → 200": (r) => r.status === 200,
      "Refresh by cookie: a new cookie, no token in the body": (r) =>
        second !== undefined && second !== first && r.json("refreshToken") === undefined,
    });
    const me = http.get(`${GATEWAY}/api/users/me`, bearer(refreshed.json("accessToken")));
    check(me, { "Token from a cookie refresh → 200": (r) => r.status === 200 });

    // Within a minute of a refresh, as from another tab, the replaced cookie
    // gets the same new one.
    const soon = withCookie("/api/auth/refresh", first);
    check(soon, {
      "Replaced cookie at once → 200, the same new cookie": (r) =>
        r.status === 200 && cookieToken(r) === second,
    });
    const third = cookieToken(withCookie("/api/auth/refresh", second));
    const stale = withCookie("/api/auth/refresh", first);
    check(stale, {
      "A cookie two refreshes old → 401, and it is removed": (r) =>
        third !== undefined &&
        r.status === 401 &&
        /^__Host-burst_refresh=; .*Max-Age=0/.test(setCookie(r)),
    });

    const again = signInForCookie();
    const out = withCookie("/api/auth/logout", cookieToken(again));
    check(out, {
      "Sign out by cookie → 204, and it is removed": (r) =>
        r.status === 204 && /^__Host-burst_refresh=; .*Max-Age=0/.test(setCookie(r)),
    });
    const ended = http.get(`${GATEWAY}/api/users/me`, bearer(again.json("accessToken")));
    check(ended, { "Token of a session signed out by cookie → 401": (r) => r.status === 401 });
  });
}
