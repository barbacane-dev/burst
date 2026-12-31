/// <reference types="node" />
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const SOURCE = readFileSync(resolve(__dirname, "../../../sw/sw.js"), "utf8");
const ORIGIN = "https://chat.example.com";

interface Listener {
  (event: Record<string, unknown>): void;
}

/** sw.js run against a stand-in for the worker's global scope. */
function worker(windows: { url: string; focus: ReturnType<typeof vi.fn>; postMessage: ReturnType<typeof vi.fn> }[] = []) {
  const listeners = new Map<string, Listener>();
  const self = {
    location: new URL(ORIGIN),
    addEventListener: (type: string, listener: Listener) => listeners.set(type, listener),
    registration: { showNotification: vi.fn<(title: string, options: object) => Promise<void>>(async () => {}) },
    clients: {
      claim: vi.fn(async () => {}),
      matchAll: vi.fn(async () => windows),
      openWindow: vi.fn(async () => null),
    },
    skipWaiting: vi.fn(),
  };
  new Function("self", SOURCE)(self);

  /** Dispatches an event and waits for what it asked the worker to finish. */
  async function dispatch(type: string, fields: Record<string, unknown>) {
    let pending: Promise<unknown> = Promise.resolve();
    listeners.get(type)!({ ...fields, waitUntil: (p: Promise<unknown>) => (pending = p) });
    await pending;
  }
  return { self, dispatch };
}

function push(payload: unknown) {
  return { data: { json: () => payload } };
}

describe("the service worker", () => {
  beforeEach(() => vi.restoreAllMocks());

  it("shows a push with the channel's tag, as the open client does", async () => {
    const { self, dispatch } = worker();
    await dispatch(
      "push",
      push({ title: "Alice in #general", body: "lunch?", tag: "ch_1", channelId: "ch_1", messageId: "msg_2" }),
    );
    expect(self.registration.showNotification).toHaveBeenCalledWith("Alice in #general", {
      body: "lunch?",
      tag: "ch_1",
      icon: "/icon-192.png",
      badge: "/badge-96.png",
      data: { url: "/channels/ch_1" },
    });
  });

  it("links a reply to its thread", async () => {
    const { self, dispatch } = worker();
    await dispatch("push", push({ title: "Alice", body: "re", tag: "ch_1", channelId: "ch_1", threadId: "msg_root" }));
    expect(self.registration.showNotification.mock.calls[0][1]).toMatchObject({
      data: { url: "/channels/ch_1?thread=msg_root" },
    });
  });

  it("shows something for a push it cannot read: every push must be shown", async () => {
    const { self, dispatch } = worker();
    await dispatch("push", {
      data: {
        json: () => {
          throw new SyntaxError("not JSON");
        },
      },
    });
    expect(self.registration.showNotification).toHaveBeenCalledWith("Burst", expect.objectContaining({ body: "" }));
  });

  it("routes an open window to the notification's page", async () => {
    const open = { url: `${ORIGIN}/channels/ch_9`, focus: vi.fn(async () => {}), postMessage: vi.fn() };
    const { self, dispatch } = worker([open]);
    const notification = { close: vi.fn(), data: { url: "/channels/ch_1?thread=msg_root" } };
    await dispatch("notificationclick", { notification });
    expect(notification.close).toHaveBeenCalled();
    expect(open.focus).toHaveBeenCalled();
    expect(open.postMessage).toHaveBeenCalledWith({ type: "navigate", url: "/channels/ch_1?thread=msg_root" });
    expect(self.clients.openWindow).not.toHaveBeenCalled();
  });

  it("opens a window when none is open", async () => {
    const { self, dispatch } = worker([]);
    await dispatch("notificationclick", { notification: { close: vi.fn(), data: { url: "/channels/ch_1" } } });
    expect(self.clients.openWindow).toHaveBeenCalledWith(`${ORIGIN}/channels/ch_1`);
  });

  it("activates a waiting build when a page asks", async () => {
    const { self, dispatch } = worker();
    await dispatch("message", { data: { type: "activate" } });
    expect(self.skipWaiting).toHaveBeenCalled();
  });
});
