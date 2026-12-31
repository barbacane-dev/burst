/**
 * Registers `/sw.js` (`ui/sw/sw.js`) and reports a new build of the client.
 * The browser installs a new build's worker beside the running one; the page
 * offers a reload and switches only when the user takes it, so nothing typed
 * is lost to an update.
 */

/** How often an open page looks for a new build, besides each time it is shown again. */
export const CHECK_INTERVAL_MS = 30 * 60 * 1000;

type Listener = () => void;

let waiting: ServiceWorker | null = null;
let container: ServiceWorkerContainer | null = null;
const listeners = new Set<Listener>();

function offer(worker: ServiceWorker) {
  waiting = worker;
  listeners.forEach((listener) => listener());
}

export function subscribeToUpdate(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether a new build is installed and waiting for a reload. */
export function updateAvailable(): boolean {
  return waiting !== null;
}

/** Switches to the new build, then reloads the page once it is in control. */
export function applyUpdate() {
  if (!waiting || !container) return;
  // Another page may have switched already, or a newer build replaced it.
  if (waiting.state !== "installed") {
    window.location.reload();
    return;
  }
  container.addEventListener("controllerchange", () => window.location.reload(), { once: true });
  waiting.postMessage({ type: "activate" });
}

export async function registerServiceWorker(
  serviceWorkers: ServiceWorkerContainer | undefined = navigator.serviceWorker,
): Promise<ServiceWorkerRegistration | null> {
  if (!serviceWorkers) return null;
  container = serviceWorkers;

  let registration: ServiceWorkerRegistration;
  try {
    registration = await serviceWorkers.register("/sw.js");
  } catch {
    // Refused over plain HTTP outside localhost, and in private windows of
    // some browsers: the client works the same without it.
    return null;
  }

  // A worker that installs while another controls the page is a new build;
  // with no controller it is the first install, and nothing changed.
  const watch = (worker: ServiceWorker | null) => {
    worker?.addEventListener("statechange", () => {
      if (worker.state === "installed" && serviceWorkers.controller) offer(worker);
    });
  };
  // The worker caches nothing, so this page loaded the newest client: a worker
  // still waiting from an earlier visit has nothing to offer it.
  registration.waiting?.postMessage({ type: "activate" });
  watch(registration.installing);
  registration.addEventListener("updatefound", () => watch(registration.installing));

  const check = () => registration.update().catch(() => {});
  setInterval(check, CHECK_INTERVAL_MS);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") check();
  });
  return registration;
}

/** Forgets the waiting build, for tests. */
export function resetForTests() {
  waiting = null;
  container = null;
  listeners.clear();
}
