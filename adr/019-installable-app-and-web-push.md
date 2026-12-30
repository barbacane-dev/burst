# ADR-019: Installable App and Web Push

**Status:** Accepted
**Date:** 2026-12-30

## Context

Burst notifies a member through the open web client: the server publishes a `notification.created` event to the member's sockets, and the tab shows a browser notification. With no tab open, nothing arrives. That is the gap a team feels first, on phones above all.

Browsers deliver notifications to a closed web app through Web Push: the client subscribes with the browser's push service (RFC 8030), the server encrypts each payload for that subscription (RFC 8291) and identifies itself with a VAPID key (RFC 8292). Safari on iOS and iPadOS 16.4 or later delivers them only to a web app added to the home screen, so push needs the client to be installable first.

## Decision

### The installable client

The Vite build ships a web app manifest, icons (maskable included) and a service worker, served by each instance from its own origin: by Burst in the all-in-one image, by nginx in the multi-service install.

The service worker has no fetch handler and caches nothing. Every request goes to the network as before, so `/api`, `/ws`, the OIDC callback and `/env.js` behave as without it, and an offline mode is out of scope. The worker exists to receive pushes and to make the client installable.

The build writes its id into `sw.js`, so each build is a new worker. A page running an older build offers a reload when the new worker installs, and switches only when the user takes it: an update never discards what someone is typing. A page that loads finds the newest client on the network, and activates a worker left waiting without asking.

`sw.js`, `manifest.webmanifest` and `env.js` are served with `Cache-Control: no-cache` on every serving path.

### Subscriptions

A subscription belongs to the member who made it, from one browser, with a device name the member sees in their device list. Its endpoint is unique: subscribing again from the same browser, as the same or another member, replaces the row. A subscription made with a Burst session ends with that session, so signing out of a shared computer stops its notifications; the client also unsubscribes when it signs out. The endpoint is a capability URL and the API never returns it.

Burst generates its VAPID key pair at first start and keeps it in the database, like its token signing keys, so every node signs with the same key and a restart does not invalidate the subscriptions. Push services want a contact in each push, and Safari refuses one without: `push.contact` when set, otherwise the instance's address, which the client sends when it subscribes.

### Delivery

Push follows the existing notification decision: the recipients `burst_core::notify` picks, per-channel preferences and do-not-disturb. It adds one rule: no push to a member who is active in a client. A client reports activity over its WebSocket while it is visible, focused and used, every 30 seconds, and reports when it stops; Burst records it in the database, one row per socket, so every node sees it. A report expires after 75 seconds, so a phone that sleeps without a word still gets pushes, and a closing socket clears its row. Burst records at most one report a second per socket, so a socket cannot become a stream of writes. An open tab that is not active still shows its own notification; it and the push carry the same tag, so the device shows one.

Encryption (aes128gcm) and the VAPID signature (ES256) use aws-lc-rs and jsonwebtoken, already in the tree. Burst sends to an endpoint only over HTTPS, without following redirects, and only to the hosts in `push.endpoint_hosts`, by default the push services of Chrome, Firefox, Safari and Edge: a member chooses the endpoint, so the list keeps Burst from posting to the hosts of its own network. Plain HTTP is accepted only for a loopback address listed there, for development and tests; a loopback address is not listed by default, since the instance's own admin port and sidecars listen there. A subscription the push service answers with 404 or 410 is deleted.

The payload carries the notification's title, the message preview, and the channel to open. The payload is encrypted for the browser, so the push service cannot read it; `push.message_text = false` leaves the message text out anyway, for teams whose policy keeps message content on the instance and off lock screens.

### Gateway

The subscription endpoints are declared in the spec like every other route. Outgoing pushes do not pass through the gateway: it owns inbound edge security ([ADR-018](018-all-in-one-default-install.md)).

## Consequences

- iPhone and iPad users must add Burst to the home screen to get notifications; the settings page says so.
- Burst makes outgoing HTTPS requests to the browser vendors' push services. An install whose network blocks them gets no push; the docs name the hosts.
- The activity reports add one database write per active client every 30 seconds.
- The desktop shell ([ROADMAP](../ROADMAP.md), Milestone 14) uses native notifications instead of the service worker.
