import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { browseChannels, listChannels } from "../channels";
import { listUsers } from "../users";
import { listAdminChannels, listAdminUsers } from "../admin";
import { listAllWebhooks } from "../webhooks";

// Lists the web client treats as complete: each must read every page, in the
// largest pages the API gives.
const lists: [string, () => Promise<{ items: unknown[] }>, string][] = [
  ["listChannels", listChannels, "/api/channels?joined=true&limit=200"],
  ["browseChannels", browseChannels, "/api/channels?limit=200"],
  ["listUsers", listUsers, "/api/users?limit=200"],
  ["listAdminUsers", listAdminUsers, "/api/admin/users?limit=200"],
  ["listAdminChannels", listAdminChannels, "/api/admin/channels?limit=200"],
  ["listAllWebhooks", listAllWebhooks, "/api/admin/webhooks?limit=200"],
];

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  });
}

describe("lists read every page", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string) =>
        url.includes("cursor=page-2")
          ? json({ items: [{ id: "c" }] })
          : json({ items: [{ id: "a" }, { id: "b" }], cursor: "page-2" }),
      ),
    );
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it.each(lists)("%s follows the cursor to the last page", async (_, list, path) => {
    const { items } = await list();

    expect(items).toEqual([{ id: "a" }, { id: "b" }, { id: "c" }]);
    const urls = vi.mocked(fetch).mock.calls.map(([url]) => String(url));
    expect(urls).toHaveLength(2);
    expect(urls[0]).toBe(path);
    expect(urls[1].startsWith(path)).toBe(true);
    expect(new URL(urls[1], "http://burst.test").searchParams.get("cursor")).toBe("page-2");
  });
});

describe("the user list", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  // Every page load reads it, and each request counts against the gateway's
  // limit of 300 a minute per person.
  it("takes five requests for 1,000 users", async () => {
    const users = Array.from({ length: 1000 }, (_, i) => ({ id: `usr_${i}` }));
    vi.stubGlobal(
      "fetch",
      vi.fn(async (url: string) => {
        const query = new URL(url, "http://burst.test").searchParams;
        const limit = Math.min(Number(query.get("limit") ?? "50"), 200);
        const start = Number(query.get("cursor") ?? "0");
        const end = start + limit;
        return json(end < users.length ? { items: users.slice(start, end), cursor: String(end) } : { items: users.slice(start) });
      }),
    );

    expect((await listUsers()).items).toHaveLength(1000);
    expect(fetch).toHaveBeenCalledTimes(5);
  });
});
