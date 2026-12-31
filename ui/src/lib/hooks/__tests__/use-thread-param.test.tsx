import { describe, it, expect, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import type { ReactNode } from "react";
import { useThreadParam } from "../use-thread-param";

function at(path: string) {
  return ({ children }: { children: ReactNode }) => <MemoryRouter initialEntries={[path]}>{children}</MemoryRouter>;
}

describe("a link to a thread", () => {
  it("opens the thread it names, then drops the parameter", () => {
    const open = vi.fn();
    const { result } = renderHook(
      () => {
        useThreadParam(open);
        return useLocation();
      },
      { wrapper: at("/channels/ch_1?thread=msg_root") },
    );
    expect(open).toHaveBeenCalledWith("msg_root");
    expect(open).toHaveBeenCalledTimes(1);
    expect(result.current.pathname).toBe("/channels/ch_1");
    expect(result.current.search).toBe("");
  });

  it("opens nothing without one", () => {
    const open = vi.fn();
    renderHook(() => useThreadParam(open), { wrapper: at("/channels/ch_1") });
    expect(open).not.toHaveBeenCalled();
  });
});
