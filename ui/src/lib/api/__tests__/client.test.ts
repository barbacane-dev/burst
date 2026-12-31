import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { apiFetch, apiFetchAll, apiFetchFormData, ApiError, setAccessToken } from "../client";
import { joinChannel } from "../channels";

describe("apiFetchFormData", () => {
  beforeEach(() => {
    vi.stubGlobal("fetch", vi.fn());
    sessionStorage.clear();
    setAccessToken(null);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("sends POST with FormData body", async () => {
    vi.mocked(fetch).mockResolvedValue(
      new Response(JSON.stringify({ id: "1" }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    const formData = new FormData();
    formData.append("content", "hello");
    await apiFetchFormData("/channels/ch-1/messages", formData);

    expect(fetch).toHaveBeenCalledOnce();
    const [url, init] = vi.mocked(fetch).mock.calls[0];
    expect(url).toBe("/api/channels/ch-1/messages");
    expect(init?.method).toBe("POST");
    expect(init?.body).toBe(formData);
  });

  it("does not set Content-Type header", async () => {
    vi.mocked(fetch).mockResolvedValue(
      new Response(JSON.stringify({ id: "1" }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    const formData = new FormData();
    formData.append("content", "hello");
    await apiFetchFormData("/channels/ch-1/messages", formData);

    const [, init] = vi.mocked(fetch).mock.calls[0];
    const headers = init?.headers as Record<string, string>;
    expect(headers["Content-Type"]).toBeUndefined();
  });

  it("includes auth token when set", async () => {
    vi.mocked(fetch).mockResolvedValue(
      new Response(JSON.stringify({ id: "1" }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    setAccessToken("my-jwt-token");

    const formData = new FormData();
    formData.append("content", "hello");
    await apiFetchFormData("/test", formData);

    const [, init] = vi.mocked(fetch).mock.calls[0];
    const headers = init?.headers as Record<string, string>;
    expect(headers["Authorization"]).toBe("Bearer my-jwt-token");
  });

  it("throws ApiError on non-ok response", async () => {
    const problem = {
      type: "urn:burst:error:validation",
      title: "Validation failed",
      status: 400,
      detail: "Content is required",
    };
    vi.mocked(fetch).mockResolvedValue(
      new Response(JSON.stringify(problem), {
        status: 400,
        headers: { "Content-Type": "application/json" },
      }),
    );

    const formData = new FormData();
    const error = await apiFetchFormData("/channels/ch-1/messages", formData).catch(
      (err: unknown) => err,
    );

    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).problem.status).toBe(400);
    expect((error as ApiError).problem.detail).toBe("Content is required");
  });
});

describe("apiFetchAll", () => {
  const page = (body: unknown) =>
    new Response(JSON.stringify(body), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    });

  beforeEach(() => {
    vi.stubGlobal("fetch", vi.fn());
    sessionStorage.clear();
    setAccessToken(null);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("asks once when the first page has no cursor", async () => {
    vi.mocked(fetch).mockResolvedValueOnce(page({ items: [1, 2] }));

    expect(await apiFetchAll("/things")).toEqual({ items: [1, 2] });
    expect(fetch).toHaveBeenCalledOnce();
    expect(vi.mocked(fetch).mock.calls[0][0]).toBe("/api/things?limit=200");
  });

  it("encodes the cursor and keeps the path's own query", async () => {
    vi.mocked(fetch)
      .mockResolvedValueOnce(page({ items: [1], cursor: "a b&c" }))
      .mockResolvedValueOnce(page({ items: [2] }));

    expect(await apiFetchAll("/things?joined=true")).toEqual({ items: [1, 2] });
    expect(vi.mocked(fetch).mock.calls[1][0]).toBe("/api/things?joined=true&limit=200&cursor=a%20b%26c");
  });

  it("stops when a page repeats the cursor it was asked for", async () => {
    vi.mocked(fetch)
      .mockResolvedValueOnce(page({ items: [1], cursor: "same" }))
      .mockResolvedValue(page({ items: [2], cursor: "same" }));

    expect(await apiFetchAll("/things")).toEqual({ items: [1, 2] });
    expect(fetch).toHaveBeenCalledTimes(2);
  });
});

describe("apiFetch content type", () => {
  beforeEach(() => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(null, { status: 204 })));
    setAccessToken(null);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  const contentType = () => {
    const [, init] = vi.mocked(fetch).mock.calls[0];
    return (init?.headers as Record<string, string>)["Content-Type"];
  };

  it("declares JSON for a request with a body", async () => {
    await apiFetch("/users/me", { method: "PATCH", body: JSON.stringify({ displayName: "A" }) });
    expect(contentType()).toBe("application/json");
  });

  it("declares nothing for a request without one, such as joining a channel", async () => {
    await joinChannel("ch_1");
    const [url, init] = vi.mocked(fetch).mock.calls[0];
    expect(url).toBe("/api/channels/ch_1/members");
    expect(init?.method).toBe("POST");
    expect(init?.body).toBeUndefined();
    expect(contentType()).toBeUndefined();
  });
});
