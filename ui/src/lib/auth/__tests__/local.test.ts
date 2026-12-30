import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import {
  hasLocalSession,
  isLocalAccountsEnabled,
  isOpenRegistration,
  lookUpInvitation,
  refreshSession,
  register,
  signIn,
  signOut,
} from "../local";
import { ApiError } from "../../api/client";

const tokens = {
  accessToken: "header.payload.signature",
  tokenType: "Bearer",
  expiresIn: 900,
  refreshTokenExpiresIn: 604800,
};

function reply(status: number, body?: unknown): Response {
  return new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  localStorage.clear();
});

afterEach(() => {
  vi.unstubAllGlobals();
  delete window.__BURST_ENV__;
});

function sent(call = 0): { url: string; init: RequestInit; body: unknown } {
  const [url, init] = fetchMock.mock.calls[call] as [string, RequestInit];
  return { url, init, body: JSON.parse(init.body as string) };
}

describe("Burst account sign-in", () => {
  it("is offered only when the instance says so", () => {
    expect(isLocalAccountsEnabled()).toBe(false);
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "false" };
    expect(isLocalAccountsEnabled()).toBe(false);
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    expect(isLocalAccountsEnabled()).toBe(true);
  });

  it("asks for the refresh token as the cookie", async () => {
    fetchMock.mockResolvedValue(reply(200, tokens));
    await expect(signIn("alice", "correct horse battery")).resolves.toEqual(tokens);
    const { url, init, body } = sent();
    expect(url).toBe("/api/auth/login");
    expect(init.method).toBe("POST");
    expect(init.credentials).toBe("same-origin");
    expect(body).toEqual({
      username: "alice",
      password: "correct horse battery",
      refreshTokenCookie: true,
    });
    expect(hasLocalSession()).toBe(true);
  });

  it("keeps the device token a session starts with, and sends it with the next sign-in", async () => {
    const device = `burst_dv_${"0a".repeat(56)}`;
    fetchMock.mockResolvedValue(reply(200, { ...tokens, deviceToken: device }));
    await signIn("alice", "correct horse battery");
    expect(sent(0).body).not.toHaveProperty("deviceToken");
    await signOut();

    fetchMock.mockResolvedValue(reply(200, tokens));
    await signIn("alice", "correct horse battery");
    expect(sent(2).body).toEqual({
      username: "alice",
      password: "correct horse battery",
      refreshTokenCookie: true,
      deviceToken: device,
    });
  });

  it("leaves out a stored device token of the wrong shape", async () => {
    localStorage.setItem("burst_device_token", "not a device token");
    fetchMock.mockResolvedValue(reply(200, tokens));
    await signIn("alice", "correct horse battery");
    expect(sent().body).not.toHaveProperty("deviceToken");
  });

  it("reports a refused sign-in with the server's detail", async () => {
    fetchMock.mockResolvedValue(
      reply(401, { type: "urn:burst:error:invalid-credentials", title: "Unauthorized", status: 401, detail: "Invalid username or password" }),
    );
    const refused = signIn("alice", "wrong");
    await expect(refused).rejects.toBeInstanceOf(ApiError);
    await expect(refused).rejects.toThrow("Invalid username or password");
    expect(hasLocalSession()).toBe(false);
  });
});

describe("the session's refresh", () => {
  it("sends an empty body, so the cookie carries the token", async () => {
    fetchMock.mockResolvedValue(reply(200, tokens));
    await expect(refreshSession()).resolves.toEqual(tokens);
    const { url, body } = sent();
    expect(url).toBe("/api/auth/refresh");
    expect(body).toEqual({});
  });

  it("answers null once the session has ended, and forgets it", async () => {
    localStorage.setItem("burst_local_session", "true");
    fetchMock.mockResolvedValue(reply(401, { title: "Unauthorized", status: 401 }));
    await expect(refreshSession()).resolves.toBeNull();
    expect(hasLocalSession()).toBe(false);
  });

  it("keeps the session when the request fails", async () => {
    localStorage.setItem("burst_local_session", "true");
    fetchMock.mockRejectedValue(new TypeError("offline"));
    await expect(refreshSession()).rejects.toThrow("offline");
    expect(hasLocalSession()).toBe(true);
  });

  it("holds the refresh lock, so tabs take turns", async () => {
    const order: string[] = [];
    const request = vi.fn(async (_name: string, run: () => Promise<unknown>) => {
      order.push("locked");
      const result = await run();
      order.push("released");
      return result;
    });
    vi.stubGlobal("navigator", { ...navigator, locks: { request } });
    fetchMock.mockImplementation(async () => {
      order.push("refresh");
      return reply(200, tokens);
    });
    await refreshSession();
    expect(request).toHaveBeenCalledWith("burst-refresh", expect.any(Function));
    expect(order).toEqual(["locked", "refresh", "released"]);
  });
});

describe("signing out", () => {
  it("ends the session in the cookie and forgets it", async () => {
    localStorage.setItem("burst_local_session", "true");
    fetchMock.mockResolvedValue(reply(204));
    await signOut();
    const { url, init, body } = sent();
    expect(url).toBe("/api/auth/logout");
    expect(body).toEqual({});
    expect(init.keepalive).toBe(true);
    expect(hasLocalSession()).toBe(false);
  });
});

describe("registration", () => {
  it("is offered only when the instance's registration is open", () => {
    expect(isOpenRegistration()).toBe(false);
    window.__BURST_ENV__ = { OPEN_REGISTRATION: "true" };
    expect(isOpenRegistration()).toBe(true);
  });

  it("sends the invitation and asks for the refresh cookie", async () => {
    fetchMock.mockResolvedValue(reply(201, tokens));
    await register({ invitationToken: "burst_inv_x", username: "dana", password: "correct horse battery" });
    const { url, body } = sent();
    expect(url).toBe("/api/auth/register");
    expect(body).toEqual({
      invitationToken: "burst_inv_x",
      username: "dana",
      password: "correct horse battery",
      refreshTokenCookie: true,
    });
    expect(hasLocalSession()).toBe(true);
  });

  it("looks an invitation up with its token in the body, never the URL", async () => {
    fetchMock.mockResolvedValue(reply(200, { role: "guest", expiresAt: "2026-12-29T15:00:00Z" }));
    await expect(lookUpInvitation("burst_inv_secret")).resolves.toEqual({
      role: "guest",
      expiresAt: "2026-12-29T15:00:00Z",
    });
    const { url, body } = sent();
    expect(url).toBe("/api/auth/invitation");
    expect(url).not.toContain("burst_inv_secret");
    expect(body).toEqual({ token: "burst_inv_secret" });
  });

  it("reports an invitation that cannot be used", async () => {
    fetchMock.mockResolvedValue(reply(401, { title: "Unauthorized", status: 401 }));
    await expect(lookUpInvitation("burst_inv_used")).rejects.toBeInstanceOf(ApiError);
  });
});
