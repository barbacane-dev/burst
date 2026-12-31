export interface ProblemDetails {
  type: string;
  title: string;
  status: number;
  detail?: string;
  errors?: { code: string; message: string; location?: string }[];
}

/** The problem type of an identity holding none of the groups the instance requires. */
export const NOT_IN_REQUIRED_GROUP = "urn:burst:error:not-in-required-group";

export class ApiError extends Error {
  public problem: ProblemDetails;
  constructor(problem: ProblemDetails) {
    super(problem.detail ?? problem.title);
    this.problem = problem;
    this.name = "ApiError";
  }
}

import { STORAGE_KEY_ACCESS_TOKEN } from "../constants";
import { getRefresher } from "./refresh";
import type { PaginatedResponse } from "./types";

// In-memory access token (JWT from the OIDC provider).
// Also persisted to sessionStorage so page reloads don't require re-login.
const SESSION_KEY = STORAGE_KEY_ACCESS_TOKEN;
let _accessToken: string | null = sessionStorage.getItem(SESSION_KEY);

export function setAccessToken(token: string | null): void {
  _accessToken = token;
  if (token) {
    sessionStorage.setItem(SESSION_KEY, token);
  } else {
    sessionStorage.removeItem(SESSION_KEY);
  }
}

export function getAccessToken(): string | null {
  return _accessToken;
}

/**
 * Sends a request with the access token. On a 401 while a session can be
 * refreshed, refreshes it and sends the request once more.
 */
async function fetchWithToken(
  url: string,
  init: RequestInit,
  headers: Record<string, string>,
): Promise<Response> {
  const send = () => {
    const withToken = { ...headers };
    if (_accessToken) {
      withToken["Authorization"] = `Bearer ${_accessToken}`;
    }
    return fetch(url, { ...init, headers: withToken });
  };
  const response = await send();
  const refresh = getRefresher();
  if (response.status === 401 && refresh && (await refresh())) {
    return send();
  }
  return response;
}

export async function apiFetch<T>(
  path: string,
  options: RequestInit = {},
): Promise<T> {
  // A JSON body only when there is one: a request without a body says nothing
  // about its type.
  const headers: Record<string, string> = {
    ...(options.body !== undefined ? { "Content-Type": "application/json" } : {}),
    ...((options.headers as Record<string, string>) ?? {}),
  };

  const url = `/api${path}`;
  const response = await fetchWithToken(url, options, headers);

  if (!response.ok) {
    const problem: ProblemDetails = await response.json().catch(() => ({
      type: "urn:burst:error:internal-error",
      title: "Request failed",
      status: response.status,
    }));
    throw new ApiError(problem);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  return response.json();
}

/**
 * Every item of a cursor-paginated list, following the cursor to the last page.
 * Stops when a page repeats the cursor it was asked for, so a faulty server
 * cannot loop it.
 */
export async function apiFetchAll<T>(path: string): Promise<PaginatedResponse<T>> {
  const items: T[] = [];
  const separator = path.includes("?") ? "&" : "?";
  let cursor: string | undefined;
  do {
    const page: PaginatedResponse<T> = await apiFetch<PaginatedResponse<T>>(
      cursor ? `${path}${separator}cursor=${encodeURIComponent(cursor)}` : path,
    );
    items.push(...page.items);
    cursor = page.cursor !== cursor ? page.cursor : undefined;
  } while (cursor);
  return { items };
}

export async function apiFetchFormData<T>(
  path: string,
  formData: FormData,
): Promise<T> {
  // No Content-Type: the browser sets it, with the multipart boundary.
  const url = `/api${path}`;
  const response = await fetchWithToken(url, { method: "POST", body: formData }, {});

  if (!response.ok) {
    const problem: ProblemDetails = await response.json().catch(() => ({
      type: "urn:burst:error:internal-error",
      title: "Request failed",
      status: response.status,
    }));
    throw new ApiError(problem);
  }

  return response.json();
}

/** Fetches a binary response, with the file name the server suggests. */
export async function apiFetchBlob(path: string): Promise<{ blob: Blob; fileName?: string }> {
  const response = await fetchWithToken(`/api${path}`, {}, {});
  if (!response.ok) {
    const problem: ProblemDetails = await response.json().catch(() => ({
      type: "urn:burst:error:internal-error",
      title: "Request failed",
      status: response.status,
    }));
    throw new ApiError(problem);
  }
  const disposition = response.headers.get("Content-Disposition") ?? "";
  const fileName = /filename="([^"]+)"/.exec(disposition)?.[1];
  return { blob: await response.blob(), fileName };
}
