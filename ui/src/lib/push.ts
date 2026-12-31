/**
 * Web push on this browser (ADR-019): whether it can receive pushes, and its
 * subscription to the signed-in member's notifications.
 */
import { ApiError } from "./api/client";
import { addPushDevice, removePushDevice } from "./api/push";
import { STORAGE_KEY_PUSH_SUBSCRIPTION } from "./constants";

export type PushAvailability =
  /** The browser can subscribe. */
  | "available"
  /** Safari on iPhone and iPad delivers pushes only to an app on the home screen. */
  | "install-first"
  /** The member blocked notifications for the site. */
  | "blocked"
  /** No service worker or Push API: an old browser, or a private window. */
  | "unsupported";

interface Environment {
  userAgent: string;
  maxTouchPoints: number;
  standalone: boolean;
  hasPush: boolean;
  permission: NotificationPermission | null;
}

function environment(): Environment {
  return {
    userAgent: navigator.userAgent,
    maxTouchPoints: navigator.maxTouchPoints ?? 0,
    standalone:
      window.matchMedia?.("(display-mode: standalone)").matches === true ||
      (navigator as Navigator & { standalone?: boolean }).standalone === true,
    hasPush: "serviceWorker" in navigator && "PushManager" in window,
    permission: typeof Notification === "undefined" ? null : Notification.permission,
  };
}

/** An iPhone or iPad, including an iPad that presents itself as a Mac. */
function isAppleMobile(env: Pick<Environment, "userAgent" | "maxTouchPoints">): boolean {
  return /iPhone|iPad|iPod/.test(env.userAgent) || (/Macintosh/.test(env.userAgent) && env.maxTouchPoints > 1);
}

export function pushAvailability(env: Environment = environment()): PushAvailability {
  if (!env.hasPush) {
    return isAppleMobile(env) && !env.standalone ? "install-first" : "unsupported";
  }
  return env.permission === "denied" ? "blocked" : "available";
}

/** "Firefox on macOS": how the member's device list names this browser. */
export function deviceName(userAgent: string = navigator.userAgent, maxTouchPoints = navigator.maxTouchPoints ?? 0): string {
  const browser =
    [
      [/Edg(e|A|iOS)?\//, "Edge"],
      [/OPR\//, "Opera"],
      [/SamsungBrowser\//, "Samsung Internet"],
      [/Firefox\/|FxiOS\//, "Firefox"],
      [/Chrome\/|CriOS\//, "Chrome"],
      [/Safari\//, "Safari"],
    ].find(([pattern]) => (pattern as RegExp).test(userAgent))?.[1] ?? "Browser";
  const os = /iPhone|iPod/.test(userAgent)
    ? "iPhone"
    : /iPad/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1)
      ? "iPad"
      : /Android/.test(userAgent)
        ? "Android"
        : /Windows/.test(userAgent)
          ? "Windows"
          : /CrOS/.test(userAgent)
            ? "ChromeOS"
            : /Macintosh|Mac OS X/.test(userAgent)
              ? "macOS"
              : /Linux/.test(userAgent)
                ? "Linux"
                : null;
  return os ? `${browser} on ${os}` : (browser as string);
}

export function base64UrlToBytes(value: string): Uint8Array<ArrayBuffer> {
  const base64 = value.replace(/-/g, "+").replace(/_/g, "/");
  const binary = atob(base64 + "=".repeat((4 - (base64.length % 4)) % 4));
  return Uint8Array.from(binary, (c) => c.charCodeAt(0));
}

/** The id the server gave this browser's subscription, if it has one. */
export function storedSubscriptionId(): string | null {
  return localStorage.getItem(STORAGE_KEY_PUSH_SUBSCRIPTION);
}

async function register(subscription: PushSubscription): Promise<string> {
  const json = subscription.toJSON();
  // Only the fields the API declares: toJSON() also gives expirationTime.
  const device = await addPushDevice({
    endpoint: json.endpoint ?? subscription.endpoint,
    keys: { p256dh: json.keys?.p256dh ?? "", auth: json.keys?.auth ?? "" },
    device: deviceName(),
    origin: window.location.origin,
  });
  localStorage.setItem(STORAGE_KEY_PUSH_SUBSCRIPTION, device.id);
  return device.id;
}

/**
 * Subscribes this browser and registers it. Call it from a click: browsers
 * ask for permission only then, which is why the registration and the key
 * are fetched beforehand.
 */
export async function enablePush(registration: ServiceWorkerRegistration, publicKey: string): Promise<string> {
  const options = { userVisibleOnly: true, applicationServerKey: base64UrlToBytes(publicKey) };
  let subscription: PushSubscription;
  try {
    subscription = await registration.pushManager.subscribe(options);
  } catch (err) {
    // A subscription made with another key, as when the instance's key
    // changed, must end before a new one is made.
    const existing = await registration.pushManager.getSubscription();
    if (!existing) throw err;
    await existing.unsubscribe();
    subscription = await registration.pushManager.subscribe(options);
  }
  return register(subscription);
}

/** Unregisters this browser and ends its subscription. */
export async function disablePush(registration: ServiceWorkerRegistration | undefined): Promise<void> {
  const id = storedSubscriptionId();
  localStorage.removeItem(STORAGE_KEY_PUSH_SUBSCRIPTION);
  if (id) {
    await removePushDevice(id).catch((err) => {
      if (!(err instanceof ApiError && err.problem.status === 404)) throw err;
    });
  }
  await (await registration?.pushManager.getSubscription())?.unsubscribe();
}

/**
 * Registers this browser's subscription again after sign-in: the browser may
 * have renewed it, or the server dropped it. Nothing happens without one.
 */
export async function syncPush(): Promise<void> {
  if (pushAvailability() !== "available" || Notification.permission !== "granted") return;
  const registration = await navigator.serviceWorker.getRegistration();
  const subscription = await registration?.pushManager.getSubscription();
  if (!subscription) {
    localStorage.removeItem(STORAGE_KEY_PUSH_SUBSCRIPTION);
    return;
  }
  try {
    await register(subscription);
  } catch (err) {
    // The instance has push off.
    if (!(err instanceof ApiError && err.problem.status === 404)) throw err;
  }
}

/**
 * Stops this browser's pushes at sign-out. The request to remove it starts at
 * once, while the access token is still set.
 */
export function endPushOnSignOut(): Promise<void> {
  const id = storedSubscriptionId();
  localStorage.removeItem(STORAGE_KEY_PUSH_SUBSCRIPTION);
  const removal = id ? removePushDevice(id).catch(() => {}) : Promise.resolve();
  const unsubscribe =
    "serviceWorker" in navigator
      ? navigator.serviceWorker
          .getRegistration()
          .then((registration) => registration?.pushManager.getSubscription())
          .then((subscription) => subscription?.unsubscribe())
          .catch(() => {})
      : Promise.resolve();
  return Promise.all([removal, unsubscribe]).then(() => {});
}
