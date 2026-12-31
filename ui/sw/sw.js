// Burst's service worker, build __BUILD_ID__.
//
// It has no fetch handler, so every request, the client's files included, goes
// to the network as if it were not installed. The build step writes the build's
// id above, so each build is a new worker, which the open pages offer as a
// reload (`ui/src/lib/service-worker.ts`).
//
// It shows the pushes Burst sends (ADR-019) and opens the channel or thread a
// notification is about when it is clicked.

self.addEventListener("activate", (event) => {
  // Takes the open pages at the first install, so the next build reaches
  // them as an update.
  event.waitUntil(self.clients.claim());
});

self.addEventListener("message", (event) => {
  if (event.data?.type === "activate") {
    self.skipWaiting();
  }
});

/** The page a notification opens: its channel, with its thread open. */
function pageFor(data) {
  if (!data?.channelId) return "/";
  const channel = `/channels/${encodeURIComponent(data.channelId)}`;
  return data.threadId ? `${channel}?thread=${encodeURIComponent(data.threadId)}` : channel;
}

self.addEventListener("push", (event) => {
  let data = {};
  try {
    data = event.data ? event.data.json() : {};
  } catch {
    // Shown anyway: a push must show a notification.
  }
  // The open client shows its notifications with the same tag, one per
  // channel, so a device shows each once.
  event.waitUntil(
    self.registration.showNotification(data.title || "Burst", {
      body: data.body || "",
      tag: data.tag || undefined,
      icon: "/icon-192.png",
      badge: "/badge-96.png",
      data: { url: pageFor(data) },
    }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const url = new URL(event.notification.data?.url || "/", self.location.origin).href;
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
      const open = windows.find((client) => new URL(client.url).origin === self.location.origin);
      if (open) {
        // The page routes itself, keeping what is typed in other channels.
        await open.focus();
        open.postMessage({ type: "navigate", url: new URL(url).pathname + new URL(url).search });
        return;
      }
      await self.clients.openWindow(url);
    })(),
  );
});
