import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import type { ReactNode } from "react";
import { AdminPage, InvitationsTab, ResetPassword } from "../admin";
import * as invitations from "../../lib/api/invitations";
import * as admin from "../../lib/api/admin";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/api/invitations", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/invitations")>();
  return { ...actual, listInvitations: vi.fn(), createInvitation: vi.fn(), revokeInvitation: vi.fn() };
});
vi.mock("../../lib/api/admin", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/admin")>();
  return { ...actual, listAdminUsers: vi.fn(), resetUserPassword: vi.fn() };
});
vi.mock("../../lib/auth/use-auth", () => ({
  useAuth: () => ({ user: { id: "usr_root", role: "admin" } }),
}));

const TOKEN = `burst_inv_${"cd".repeat(32)}`;
const pending = {
  id: "inv_0193a5e0-7c1a-7000-8000-000000000050",
  role: "member",
  note: "for Dana",
  createdAt: "2026-12-28T15:00:00Z",
  expiresAt: "2026-12-29T15:00:00Z",
};

function wrap(children: ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <MemoryRouter>
      <QueryClientProvider client={qc}>{children}</QueryClientProvider>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  vi.mocked(invitations.listInvitations).mockReset().mockResolvedValue({ items: [pending] });
  vi.mocked(invitations.createInvitation)
    .mockReset()
    .mockResolvedValue({ ...pending, id: "inv_new", role: "guest", note: "Gus", token: TOKEN });
  vi.mocked(invitations.revokeInvitation).mockReset().mockResolvedValue(undefined);
  vi.mocked(admin.listAdminUsers).mockReset().mockResolvedValue({ items: [] });
  vi.mocked(admin.resetUserPassword).mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  delete window.__BURST_ENV__;
  vi.unstubAllGlobals();
});

describe("the invitations tab", () => {
  it("offers every role but admin", () => {
    wrap(<InvitationsTab />);
    const options = within(screen.getByLabelText("Role"))
      .getAllByRole("option")
      .map((o) => (o as HTMLOptionElement).value);
    expect(options.sort()).toEqual(["guest", "integrator", "member", "moderator"]);
  });

  it("creates an invitation and shows its link once", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    wrap(<InvitationsTab />);
    fireEvent.change(screen.getByLabelText("Role"), { target: { value: "guest" } });
    fireEvent.change(screen.getByLabelText("For (optional)"), { target: { value: " Gus " } });
    fireEvent.click(screen.getByRole("button", { name: "Invite" }));

    const link = (await screen.findByLabelText("Invitation link")) as HTMLInputElement;
    expect(invitations.createInvitation).toHaveBeenCalledWith({ role: "guest", note: "Gus" });
    expect(link.value).toBe(`${window.location.origin}/invite#${TOKEN}`);
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await screen.findByRole("button", { name: "Copied" });
    expect(writeText).toHaveBeenCalledWith(link.value);
  });

  it("lists the invitations still usable, and revokes one", async () => {
    wrap(<InvitationsTab />);
    await screen.findByText("for Dana");
    fireEvent.click(screen.getByRole("button", { name: "Revoke" }));
    await waitFor(() => expect(invitations.revokeInvitation).toHaveBeenCalledWith(pending.id));
  });

  it("is a tab only when the instance has Burst accounts", async () => {
    wrap(<AdminPage />);
    expect(screen.queryByRole("button", { name: /Invitations/ })).toBeNull();
  });

  it("appears with Burst accounts", () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    wrap(<AdminPage />);
    expect(screen.getByRole("button", { name: /Invitations/ })).toBeTruthy();
  });
});

describe("a password reset", () => {
  it("sets the password and says the sessions ended", async () => {
    wrap(<ResetPassword userId="usr_erin" username="erin" />);
    fireEvent.change(screen.getByLabelText("New password for @erin"), {
      target: { value: "a different horse battery" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Set password" }));
    expect(await screen.findByRole("status")).toHaveTextContent("their sessions have ended");
    expect(admin.resetUserPassword).toHaveBeenCalledWith("usr_erin", "a different horse battery");
  });

  it("shows why the server refused it", async () => {
    vi.mocked(admin.resetUserPassword).mockRejectedValue(
      new ApiError({
        type: "urn:burst:error:conflict",
        title: "Conflict",
        status: 409,
        detail: "the account signs in through its identity provider",
      }),
    );
    wrap(<ResetPassword userId="usr_frank" username="frank" />);
    fireEvent.change(screen.getByLabelText("New password for @frank"), {
      target: { value: "a different horse battery" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Set password" }));
    expect(await screen.findByRole("status")).toHaveTextContent("signs in through its identity provider");
  });
});
