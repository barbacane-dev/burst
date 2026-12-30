/**
 * Reports over the WebSocket whether this client is in use: visible, focused
 * and used in the last few minutes. While it is, the server holds the
 * member's web pushes back (ADR-019).
 */

/** How often an active client repeats that it is; the server's record lasts 75 seconds. */
export const REPEAT_MS = 30_000;
/** How long without input before a visible, focused client counts as idle. */
export const IDLE_AFTER_MS = 3 * 60_000;

const INPUT_EVENTS = ["pointerdown", "pointermove", "keydown", "wheel", "touchstart"] as const;

export interface ActivityTracker {
  /** Sends the current state again, as to a socket that just opened. */
  resend(): void;
  stop(): void;
}

export function trackActivity(
  send: (active: boolean) => void,
  doc: Document = document,
  win: Window = window,
  now: () => number = Date.now,
): ActivityTracker {
  let lastInput = now();
  let active: boolean | null = null;

  const inUse = () =>
    doc.visibilityState === "visible" && doc.hasFocus() && now() - lastInput < IDLE_AFTER_MS;

  const update = () => {
    const next = inUse();
    if (next !== active) {
      active = next;
      send(next);
    }
  };
  const onInput = () => {
    lastInput = now();
    if (!active) update();
  };

  const repeat = win.setInterval(() => {
    const was = active;
    update();
    // A state that just changed was sent by update().
    if (active && was) send(true);
  }, REPEAT_MS);
  doc.addEventListener("visibilitychange", update);
  win.addEventListener("focus", update);
  win.addEventListener("blur", update);
  for (const name of INPUT_EVENTS) win.addEventListener(name, onInput, { passive: true });
  update();

  return {
    resend() {
      active = inUse();
      send(active);
    },
    stop() {
      win.clearInterval(repeat);
      doc.removeEventListener("visibilitychange", update);
      win.removeEventListener("focus", update);
      win.removeEventListener("blur", update);
      for (const name of INPUT_EVENTS) win.removeEventListener(name, onInput);
    },
  };
}
