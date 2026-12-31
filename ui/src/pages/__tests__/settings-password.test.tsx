import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import type { ReactNode } from "react";
import { PasswordSection, SettingsPage } from "../settings";
import * as users from "../../lib/api/users";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/api/users", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/users")>();
  return {
    ...actual,
    changeMyPassword: vi.fn(),
    getMyDoNotDisturb: vi.fn().mockResolvedValue({}),
  };
});
vi.mock("../../lib/auth/use-auth", () => ({
  useAuth: () => ({
    user: {
      id: "usr_alice",
      username: "alice",
      displayName: "Alice",
      role: "member",
      status: "online",
      isBot: false,
      createdAt: "2026-12-30T08:00:00Z",
    },
    logout: vi.fn(),
  }),
}));

function wrap(children: ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter>
      <QueryClientProvider client={qc}>{children}</QueryClientProvider>
    </MemoryRouter>,
  );
}

function fill(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
}

beforeEach(() => {
  vi.mocked(users.changeMyPassword).mockReset().mockResolvedValue(undefined);
  localStorage.clear();
});

describe("changing my password", () => {
  it("is offered to a Burst account's session only", () => {
    const { unmount } = wrap(<SettingsPage />);
    expect(screen.queryByRole("heading", { name: "Password" })).toBeNull();
    unmount();

    localStorage.setItem("burst_local_session", "true");
    wrap(<SettingsPage />);
    expect(screen.getByRole("heading", { name: "Password" })).toBeTruthy();
  });

  it("sends the current and the new password, then says the other sessions ended", async () => {
    wrap(<PasswordSection />);
    fill("Current password", "correct horse battery");
    fill("New password", "a different horse battery");
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));

    expect(await screen.findByRole("status")).toHaveTextContent("Your other sessions are signed out");
    expect(users.changeMyPassword).toHaveBeenCalledWith("correct horse battery", "a different horse battery");
    expect((screen.getByLabelText("Current password") as HTMLInputElement).value).toBe("");
  });

  it("shows the server's detail when the current password is wrong", async () => {
    vi.mocked(users.changeMyPassword).mockRejectedValue(
      new ApiError({
        type: "urn:burst:error:forbidden",
        title: "Forbidden",
        status: 403,
        detail: "The current password is wrong",
      }),
    );
    wrap(<PasswordSection />);
    fill("Current password", "not the password");
    fill("New password", "a different horse battery");
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));

    expect(await screen.findByRole("status")).toHaveTextContent("The current password is wrong");
  });
});
