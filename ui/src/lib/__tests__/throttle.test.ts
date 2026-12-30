import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { throttle } from "../utils";

describe("throttle", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("runs the first call at once and the calls of a burst once after it", () => {
    const run = vi.fn();
    const throttled = throttle(run, 2000);
    throttled();
    expect(run).toHaveBeenCalledTimes(1);
    for (let i = 0; i < 50; i++) throttled();
    expect(run).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(2000);
    expect(run).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(10_000);
    expect(run).toHaveBeenCalledTimes(2);
  });

  it("runs at once again after a quiet wait", () => {
    const run = vi.fn();
    const throttled = throttle(run, 2000);
    throttled();
    vi.advanceTimersByTime(2500);
    throttled();
    expect(run).toHaveBeenCalledTimes(2);
  });
});
