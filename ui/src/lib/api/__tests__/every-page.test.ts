import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { browseChannels, listChannels } from "../channels";
import { listUsers } from "../users";
import { listAdminChannels, listAdminUsers } from "../admin";
import { listAllWebhooks } from "../webhooks";

// Lists the web client treats as complete: each must read every page.
const lists: [string, () => Promise<{ items: unknown[] }>, string][] = [
  ["listChannels", listChannels, "/api/channels?joined=true"],
  ["browseChannels", browseChannels, "/api/channels"],
  ["listUsers", listUsers, "/api/users"],
  ["listAdminUsers", listAdminUsers, "/api/admin/users"],
  ["listAdminChannels", listAdminChannels, "/api/admin/channels"],
  ["listAllWebhooks", listAllWebhooks, "/api/admin/webhooks"],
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
