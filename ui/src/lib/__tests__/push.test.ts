import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import * as api from "../api/push";
import { ApiError } from "../api/client";
import {
  base64UrlToBytes,
  deviceName,
  disablePush,
  enablePush,
  endPushOnSignOut,
  pushAvailability,
  storedSubscriptionId,
  syncPush,
} from "../push";

vi.mock("../api/push", () => ({
  addPushDevice: vi.fn(),
  removePushDevice: vi.fn(),
  getPushKey: vi.fn(),
  listPushDevices: vi.fn(),
}));

const KEY = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
const FIREFOX_MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14.5; rv:134.0) Gecko/20100101 Firefox/134.0";
const SAFARI_IPHONE =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Mobile/15E148 Safari/604.1";
const SAFARI_IPAD_AS_MAC =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15";
const CHROME_ANDROID =
  "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/132.0.0.0 Mobile Safari/537.36";
const EDGE_WINDOWS =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/132.0.0.0 Safari/537.36 Edg/132.0.0.0";

const env = (over: Partial<Parameters<typeof pushAvailability>[0]> = {}) => ({
  userAgent: FIREFOX_MAC,
  maxTouchPoints: 0,
  standalone: false,
  hasPush: true,
  permission: "default" as NotificationPermission,
  ...over,
});

class FakeSubscription {
  unsubscribe = vi.fn(async () => true);
  endpoint: string;
  constructor(endpoint: string) {
    this.endpoint = endpoint;
  }
  toJSON() {
    return { endpoint: this.endpoint, expirationTime: null, keys: { p256dh: KEY, auth: "BTBZMqHH6r4Tts7J_aSIgg" } };
  }
}

function fakeRegistration(existing: FakeSubscription | null = null) {
  const pushManager = {
    current: existing,
    subscribe: vi.fn(async () => {
      if (pushManager.current) throw new DOMException("another key", "InvalidStateError");
      pushManager.current = new FakeSubscription("https://fcm.googleapis.com/fcm/send/new");
      return pushManager.current;
    }),
    getSubscription: vi.fn(async () => pushManager.current),
  };
  for (const sub of [existing]) {
    sub?.unsubscribe.mockImplementation(async () => {
      pushManager.current = null;
      return true;
    });
  }
  return { pushManager } as unknown as ServiceWorkerRegistration & { pushManager: typeof pushManager };
}

beforeEach(() => {
  localStorage.clear();
  vi.mocked(api.addPushDevice).mockReset().mockResolvedValue({ id: "psub_1", device: "x", createdAt: "" });
  vi.mocked(api.removePushDevice).mockReset().mockResolvedValue(undefined);
});

afterEach(() => vi.unstubAllGlobals());

describe("whether this browser can receive pushes", () => {
  it("can, with the Push API and notifications not blocked", () => {
    expect(pushAvailability(env())).toBe("available");
  });

  it("cannot while the member blocks notifications", () => {
    expect(pushAvailability(env({ permission: "denied" }))).toBe("blocked");
  });

  it("asks iPhone and iPad users to add Burst to the home screen first", () => {
    expect(pushAvailability(env({ hasPush: false, userAgent: SAFARI_IPHONE }))).toBe("install-first");
    expect(pushAvailability(env({ hasPush: false, userAgent: SAFARI_IPAD_AS_MAC, maxTouchPoints: 5 }))).toBe(
      "install-first",
    );
    expect(pushAvailability(env({ hasPush: true, userAgent: SAFARI_IPHONE, standalone: true }))).toBe("available");
  });

  it("cannot without the Push API elsewhere", () => {
    expect(pushAvailability(env({ hasPush: false }))).toBe("unsupported");
    expect(pushAvailability(env({ hasPush: false, userAgent: SAFARI_IPAD_AS_MAC }))).toBe("unsupported");
  });
});

describe("naming the device", () => {
  it.each([
    [FIREFOX_MAC, 0, "Firefox on macOS"],
    [SAFARI_IPHONE, 5, "Safari on iPhone"],
    [SAFARI_IPAD_AS_MAC, 5, "Safari on iPad"],
    [CHROME_ANDROID, 5, "Chrome on Android"],
    [EDGE_WINDOWS, 0, "Edge on Windows"],
    ["curl/8.0", 0, "Browser"],
  ])("%s", (ua, touch, name) => {
    expect(deviceName(ua, touch)).toBe(name);
  });
});

it("decodes the server's key to the bytes browsers subscribe with", () => {
  const bytes = base64UrlToBytes(KEY);
  expect(bytes).toHaveLength(65);
  expect(bytes[0]).toBe(4);
});

describe("turning push on and off", () => {
  it("subscribes with the key and registers only the fields the API declares", async () => {
    const registration = fakeRegistration();
    expect(await enablePush(registration, KEY)).toBe("psub_1");
    expect(registration.pushManager.subscribe).toHaveBeenCalledWith({
      userVisibleOnly: true,
      applicationServerKey: base64UrlToBytes(KEY),
    });
    const sent = vi.mocked(api.addPushDevice).mock.calls[0][0];
    expect(Object.keys(sent).sort()).toEqual(["device", "endpoint", "keys", "origin"]);
    expect(sent.endpoint).toBe("https://fcm.googleapis.com/fcm/send/new");
    expect(sent.origin).toBe(window.location.origin);
    expect(storedSubscriptionId()).toBe("psub_1");
  });

  it("replaces a subscription made with another key", async () => {
    const old = new FakeSubscription("https://fcm.googleapis.com/fcm/send/old");
    const registration = fakeRegistration(old);
    await enablePush(registration, KEY);
    expect(old.unsubscribe).toHaveBeenCalled();
    expect(vi.mocked(api.addPushDevice).mock.calls[0][0].endpoint).toBe("https://fcm.googleapis.com/fcm/send/new");
  });

  it("removes the device and ends the browser's subscription", async () => {
    const current = new FakeSubscription("https://fcm.googleapis.com/fcm/send/x");
    localStorage.setItem("burst_push_subscription", "psub_9");
    await disablePush(fakeRegistration(current));
    expect(api.removePushDevice).toHaveBeenCalledWith("psub_9");
    expect(current.unsubscribe).toHaveBeenCalled();
    expect(storedSubscriptionId()).toBeNull();
  });

  it("ends the subscription even when the server already forgot the device", async () => {
    const current = new FakeSubscription("https://fcm.googleapis.com/fcm/send/x");
    localStorage.setItem("burst_push_subscription", "psub_9");
    vi.mocked(api.removePushDevice).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:not-found", title: "Not Found", status: 404 }),
    );
    await disablePush(fakeRegistration(current));
    expect(current.unsubscribe).toHaveBeenCalled();
  });
});

describe("after sign-in and at sign-out", () => {
  function withServiceWorker(registration: ServiceWorkerRegistration | undefined) {
    vi.stubGlobal("Notification", { permission: "granted" });
    vi.stubGlobal("PushManager", function PushManager() {});
    Object.defineProperty(navigator, "serviceWorker", {
      configurable: true,
      value: { getRegistration: vi.fn(async () => registration) },
    });
  }

  afterEach(() => {
    Reflect.deleteProperty(navigator, "serviceWorker");
  });

  it("registers the browser's subscription again, which may have been renewed", async () => {
    withServiceWorker(fakeRegistration(new FakeSubscription("https://fcm.googleapis.com/fcm/send/renewed")));
    await syncPush();
    expect(vi.mocked(api.addPushDevice).mock.calls[0][0].endpoint).toBe(
      "https://fcm.googleapis.com/fcm/send/renewed",
    );
    expect(storedSubscriptionId()).toBe("psub_1");
  });

  it("registers nothing for a browser with no subscription, and forgets its id", async () => {
    localStorage.setItem("burst_push_subscription", "psub_old");
    withServiceWorker(fakeRegistration(null));
    await syncPush();
    expect(api.addPushDevice).not.toHaveBeenCalled();
    expect(storedSubscriptionId()).toBeNull();
  });

  it("starts removing the device at once at sign-out, while the token is set", async () => {
    const current = new FakeSubscription("https://fcm.googleapis.com/fcm/send/x");
    withServiceWorker(fakeRegistration(current));
    localStorage.setItem("burst_push_subscription", "psub_9");
    const done = endPushOnSignOut();
    expect(api.removePushDevice).toHaveBeenCalledWith("psub_9");
    await done;
    expect(current.unsubscribe).toHaveBeenCalled();
    expect(storedSubscriptionId()).toBeNull();
  });
});
