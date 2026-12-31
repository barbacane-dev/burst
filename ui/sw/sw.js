// Burst's service worker, build __BUILD_ID__.
//
// It has no fetch handler, so every request, the client's files included, goes
// to the network as if it were not installed. The build step writes the build's
// id above, so each build is a new worker, which the open pages offer as a
// reload (`ui/src/lib/service-worker.ts`).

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
