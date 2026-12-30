/**
 * Burst's own accounts (ADR-015). The refresh token lives in the
 * `__Host-burst_refresh` cookie, HttpOnly, which no script reads: these calls
 * only ask for it and let the browser send it back.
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
  /** Given when a session starts; sent with this browser's next sign-in. */
  deviceToken?: string;
}

/** A new account, with the invitation it comes with, if any. */
export interface RegisterRequest {
  invitationToken?: string;
  username: string;
  password: string;
  displayName?: string;
  email?: string;
}

/** What an invitation still usable grants. */
export interface InvitationSummary {
  role: string;
  expiresAt: string;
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
/**
 * localStorage: the device token of the last session this browser started.
 * Sent with the next sign-in, it keeps failures elsewhere from locking this
 * browser out; it grants nothing by itself.
 */
const DEVICE_TOKEN = "burst_device_token";
const DEVICE_TOKEN_SHAPE = /^burst_dv_[0-9a-f]{112}$/;
/** Web Locks name: one tab at a time refreshes, so two never present the same cookie. */
const REFRESH_LOCK = "burst-refresh";

/** Whether the instance signs people in with Burst accounts (`LOCAL_ACCOUNTS`). */
export function isLocalAccountsEnabled(): boolean {
  return runtimeEnv("LOCAL_ACCOUNTS") === "true";
}

/** Whether anyone may create an account without an invitation (`OPEN_REGISTRATION`). */
export function isOpenRegistration(): boolean {
  return runtimeEnv("OPEN_REGISTRATION") === "true";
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
  const body: AuthTokens = await response.json();
  if (body.deviceToken) {
    localStorage.setItem(DEVICE_TOKEN, body.deviceToken);
  }
  return body;
}

export async function signIn(username: string, password: string): Promise<AuthTokens> {
  const stored = localStorage.getItem(DEVICE_TOKEN);
  const deviceToken = stored && DEVICE_TOKEN_SHAPE.test(stored) ? stored : undefined;
  return tokens(
    await post("login", { username, password, refreshTokenCookie: true, deviceToken }),
  );
}

/** Creates the first admin and signs them in. */
export async function bootstrap(request: BootstrapRequest): Promise<AuthTokens> {
  return tokens(await post("bootstrap", { ...request, refreshTokenCookie: true }));
}

/** Creates an account, with an invitation or while registration is open, and signs it in. */
export async function register(request: RegisterRequest): Promise<AuthTokens> {
  return tokens(await post("register", { ...request, refreshTokenCookie: true }));
}

/** What an invitation grants, or an `ApiError` once it cannot be used. */
export async function lookUpInvitation(token: string): Promise<InvitationSummary> {
  const response = await post("invitation", { token });
  if (!response.ok) {
    throw await problem(response);
  }
  return response.json();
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
