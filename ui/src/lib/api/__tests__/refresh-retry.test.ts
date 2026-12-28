import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { apiFetch, apiFetchFormData, ApiError, setAccessToken } from "../client";
import { setRefresher } from "../refresh";

function reply(status: number, body: unknown = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const unauthorized = { type: "urn:burst:error:unauthorized", title: "Unauthorized", status: 401 };

function authorization(call: number): string | undefined {
  const init = vi.mocked(fetch).mock.calls[call][1] as RequestInit;
  return (init.headers as Record<string, string>)["Authorization"];
}

describe("a request answered 401", () => {
  beforeEach(() => {
    vi.stubGlobal("fetch", vi.fn());
    setAccessToken("expired");
  });

  afterEach(() => {
    setRefresher(null);
    setAccessToken(null);
    vi.unstubAllGlobals();
  });

  it("is sent once more with the refreshed token", async () => {
    vi.mocked(fetch)
      .mockResolvedValueOnce(reply(401, unauthorized))
      .mockResolvedValueOnce(reply(200, { username: "alice" }));
    const refresher = vi.fn(async () => {
      setAccessToken("fresh");
      return true;
    });
    setRefresher(refresher);

    await expect(apiFetch("/users/me")).resolves.toEqual({ username: "alice" });
    expect(refresher).toHaveBeenCalledOnce();
    expect(authorization(0)).toBe("Bearer expired");
    expect(authorization(1)).toBe("Bearer fresh");
  });

  it("fails when the session cannot be refreshed, without sending it again", async () => {
    vi.mocked(fetch).mockResolvedValue(reply(401, unauthorized));
    setRefresher(async () => false);

    await expect(apiFetch("/users/me")).rejects.toBeInstanceOf(ApiError);
    expect(fetch).toHaveBeenCalledOnce();
  });

  it("is retried at most once", async () => {
    vi.mocked(fetch).mockResolvedValue(reply(401, unauthorized));
    const refresher = vi.fn(async () => true);
    setRefresher(refresher);

    await expect(apiFetch("/users/me")).rejects.toBeInstanceOf(ApiError);
    expect(refresher).toHaveBeenCalledOnce();
    expect(fetch).toHaveBeenCalledTimes(2);
  });

  it("fails as before when no session can be refreshed", async () => {
    vi.mocked(fetch).mockResolvedValue(reply(401, unauthorized));
    await expect(apiFetch("/users/me")).rejects.toBeInstanceOf(ApiError);
    expect(fetch).toHaveBeenCalledOnce();
  });

  it("is retried for an upload too", async () => {
    vi.mocked(fetch)
      .mockResolvedValueOnce(reply(401, unauthorized))
      .mockResolvedValueOnce(reply(200, { id: "msg_1" }));
    setRefresher(async () => {
      setAccessToken("fresh");
      return true;
    });
    const form = new FormData();
    form.append("content", "hello");

    await expect(apiFetchFormData("/channels/ch_1/messages", form)).resolves.toEqual({ id: "msg_1" });
    const retried = vi.mocked(fetch).mock.calls[1][1] as RequestInit;
    expect(retried.body).toBe(form);
    expect(authorization(1)).toBe("Bearer fresh");
  });
});
