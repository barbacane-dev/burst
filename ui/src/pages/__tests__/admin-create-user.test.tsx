import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import type { ReactNode } from "react";
import { AdminPage, CreateUser } from "../admin";
import * as admin from "../../lib/api/admin";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/api/admin", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/admin")>();
  return { ...actual, listAdminUsers: vi.fn(), createAdminUser: vi.fn() };
});
vi.mock("../../lib/auth/use-auth", () => ({
  useAuth: () => ({ user: { id: "usr_root", role: "admin" } }),
}));

const dana = {
  id: "usr_0193a5e0-7c1a-7000-8000-000000000060",
  username: "dana",
  displayName: "Dana Scully",
  role: "moderator",
  isBot: false,
  createdAt: "2026-12-29T15:00:00Z",
};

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
  vi.mocked(admin.listAdminUsers).mockReset().mockResolvedValue({ items: [] });
  vi.mocked(admin.createAdminUser).mockReset().mockResolvedValue(dana);
});

afterEach(() => {
  delete window.__BURST_ENV__;
});

describe("creating a user", () => {
  it("is offered with Burst accounts", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    wrap(<AdminPage />);
    expect(await screen.findByRole("button", { name: "Create user" })).toBeTruthy();
  });

  it("is not offered when an identity provider signs people in", async () => {
    wrap(<AdminPage />);
    await screen.findByText("No users found.");
    expect(screen.queryByRole("button", { name: "Create user" })).toBeNull();
  });

  it("offers every role, member first chosen", () => {
    wrap(<CreateUser />);
    fireEvent.click(screen.getByRole("button", { name: "Create user" }));
    const select = screen.getByLabelText("Role") as HTMLSelectElement;
    const options = within(select)
      .getAllByRole("option")
      .map((o) => (o as HTMLOptionElement).value);
    expect(options).toEqual(["admin", "integrator", "moderator", "member", "guest"]);
    expect(select.value).toBe("member");
  });

  it("creates the account with its role and says it can sign in", async () => {
    wrap(<CreateUser />);
    fireEvent.click(screen.getByRole("button", { name: "Create user" }));
    fill("Username", "dana");
    fill("Display name (optional)", " Dana Scully ");
    fill("Password", "correct horse battery");
    fireEvent.change(screen.getByLabelText("Role"), { target: { value: "moderator" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    expect(await screen.findByRole("status")).toHaveTextContent("@dana can sign in");
    expect(admin.createAdminUser).toHaveBeenCalledWith({
      username: "dana",
      password: "correct horse battery",
      role: "moderator",
      displayName: "Dana Scully",
      email: undefined,
    });
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe("");
  });

  it("shows why the server refused it", async () => {
    vi.mocked(admin.createAdminUser).mockRejectedValue(
      new ApiError({
        type: "urn:burst:error:conflict",
        title: "Conflict",
        status: 409,
        detail: "the username 'dana' is taken",
      }),
    );
    wrap(<CreateUser />);
    fireEvent.click(screen.getByRole("button", { name: "Create user" }));
    fill("Username", "dana");
    fill("Password", "correct horse battery");
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByRole("status")).toHaveTextContent("the username 'dana' is taken");
  });
});
