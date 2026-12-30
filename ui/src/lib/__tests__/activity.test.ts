import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { IDLE_AFTER_MS, REPEAT_MS, trackActivity } from "../activity";

/** A page whose visibility and focus the test sets. */
function page() {
  const doc = new EventTarget() as EventTarget & { visibilityState: string; hasFocus: () => boolean; focused: boolean };
  doc.visibilityState = "visible";
  doc.focused = true;
  doc.hasFocus = () => doc.focused;
  return doc;
}

describe("reporting whether the client is in use", () => {
  let doc: ReturnType<typeof page>;
  let sent: boolean[];

  beforeEach(() => {
    vi.useFakeTimers();
    doc = page();
    sent = [];
  });

  afterEach(() => vi.useRealTimers());

  const start = () =>
    trackActivity((active) => sent.push(active), doc as unknown as Document, window, () => Date.now());

  it("reports at once, and repeats while active", () => {
    const tracker = start();
    expect(sent).toEqual([true]);
    vi.advanceTimersByTime(REPEAT_MS);
    vi.advanceTimersByTime(REPEAT_MS);
    expect(sent).toEqual([true, true, true]);
    tracker.stop();
  });

  it("reports inactive when the page is hidden, and does not repeat it", () => {
    const tracker = start();
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(sent).toEqual([true, false]);
    vi.advanceTimersByTime(3 * REPEAT_MS);
    expect(sent).toEqual([true, false]);
    tracker.stop();
  });

  it("reports inactive when the window loses focus, and active when it gets it back", () => {
    const tracker = start();
    doc.focused = false;
    window.dispatchEvent(new Event("blur"));
    doc.focused = true;
    window.dispatchEvent(new Event("focus"));
    expect(sent).toEqual([true, false, true]);
    tracker.stop();
  });

  it("goes idle without input, and is active again at the next input", () => {
    const tracker = start();
    vi.advanceTimersByTime(IDLE_AFTER_MS + REPEAT_MS);
    expect(sent.at(-1)).toBe(false);
    const count = sent.length;
    window.dispatchEvent(new Event("keydown"));
    expect(sent.slice(count)).toEqual([true]);
    tracker.stop();
  });

  it("sends the current state again for a socket that just opened", () => {
    const tracker = start();
    tracker.resend();
    expect(sent).toEqual([true, true]);
    tracker.stop();
  });

  it("stops listening and repeating when stopped", () => {
    const tracker = start();
    tracker.stop();
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    vi.advanceTimersByTime(3 * REPEAT_MS);
    expect(sent).toEqual([true]);
  });
});
