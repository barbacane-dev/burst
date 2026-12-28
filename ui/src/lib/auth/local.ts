/**
 * Burst's own accounts (ADR-015). The refresh token lives in the
 * `burst_refresh` cookie, HttpOnly, which no script reads: these calls only
 * ask for it and let the browser send it back.
 */

import { ApiError, type ProblemDetails } from "../api/client";
import { runtimeEnv } from "../env";

/** The tokens a sign-in, bootstrap or refresh returns; the refresh token is the cookie. */
export interface AuthTokens {
  accessToken: string;
  tokenType: "Bearer";
  /** Seconds until the access token expires. */
  expiresIn: number;
  refreshTokenExpiresIn: number;
}

export interface BootstrapRequest {
  setupToken: string;
  username: string;
  password: string;
  displayName?: string;
  email?: string;
}

/** localStorage: this browser holds a Burst session cookie worth refreshing. */
const SESSION_FLAG = "burst_local_session";
/** Web Locks name: one tab at a time refreshes, so two never present the same cookie. */
const REFRESH_LOCK = "burst-refresh";

/** Whether the instance signs people in with Burst accounts (`LOCAL_ACCOUNTS`). */
export function isLocalAccountsEnabled(): boolean {
  return runtimeEnv("LOCAL_ACCOUNTS") === "true";
}

export function hasLocalSession(): boolean {
  return localStorage.getItem(SESSION_FLAG) === "true";
}

function markLocalSession(active: boolean): void {
  if (active) {
    localStorage.setItem(SESSION_FLAG, "true");
  } else {
    localStorage.removeItem(SESSION_FLAG);
  }
}

async function post(path: string, body: unknown, keepalive = false): Promise<Response> {
  return fetch(`/api/auth/${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify(body),
    keepalive,
  });
}

async function problem(response: Response): Promise<ApiError> {
  const details: ProblemDetails = await response.json().catch(() => ({
    type: "urn:burst:error:internal-error",
    title: "Request failed",
    status: response.status,
  }));
  return new ApiError(details);
}

async function tokens(response: Response): Promise<AuthTokens> {
  if (!response.ok) {
    throw await problem(response);
  }
  markLocalSession(true);
  return response.json();
}

export async function signIn(username: string, password: string): Promise<AuthTokens> {
  return tokens(await post("login", { username, password, refreshTokenCookie: true }));
}

/** Creates the first admin and signs them in. */
export async function bootstrap(request: BootstrapRequest): Promise<AuthTokens> {
  return tokens(await post("bootstrap", { ...request, refreshTokenCookie: true }));
}

/** Whether the instance has no user yet, so the first admin can be created. */
export async function isBootstrapAvailable(): Promise<boolean> {
  const response = await fetch("/api/auth/bootstrap");
  if (!response.ok) {
    return false;
  }
  const status: { available: boolean } = await response.json();
  return status.available;
}

/**
 * New tokens for the session in the cookie, or `null` once it has ended.
 * Tabs take turns, since the cookie changes with each refresh.
 */
export async function refreshSession(): Promise<AuthTokens | null> {
  const run = async () => {
    const response = await post("refresh", {});
    if (response.status === 401) {
      markLocalSession(false);
      return null;
    }
    return tokens(response);
  };
  return navigator.locks ? navigator.locks.request(REFRESH_LOCK, run) : run();
}

/**
 * Ends the session in the cookie, which Burst removes. The request outlives
 * the page, so closing the tab right after still signs out.
 */
export async function signOut(): Promise<void> {
  markLocalSession(false);
  await post("logout", {}, true);
}
