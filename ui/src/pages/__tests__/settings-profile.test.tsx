import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { SettingsPage } from "../settings";
import * as users from "../../lib/api/users";

const { updateUser } = vi.hoisted(() => ({ updateUser: vi.fn() }));

vi.mock("../../lib/api/users", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/users")>();
  return { ...actual, updateMe: vi.fn(), getMyDoNotDisturb: vi.fn().mockResolvedValue({}) };
});
vi.mock("../../lib/auth/use-auth", () => ({
  useAuth: () => ({
    user: { id: "usr_alice", username: "alice", displayName: "Alice", role: "member", status: "online", isBot: false, createdAt: "2026-12-30T08:00:00Z" },
    logout: vi.fn(),
    updateUser,
  }),
}));

describe("saving the profile", () => {
  it("shows the new name wherever the signed-in user appears", async () => {
    const renamed = { id: "usr_alice", username: "alice", displayName: "Alice Liddell", role: "member" };
    vi.mocked(users.updateMe).mockResolvedValue(renamed as never);
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <MemoryRouter>
        <QueryClientProvider client={qc}>
          <SettingsPage />
        </QueryClientProvider>
      </MemoryRouter>,
    );
    fireEvent.change(screen.getByLabelText("Display name"), { target: { value: "Alice Liddell" } });
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(updateUser).toHaveBeenCalledWith(renamed));
  });
});
