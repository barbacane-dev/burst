import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { JoinPage } from "../join";
import * as local from "../../lib/auth/local";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/auth/local", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/auth/local")>();
  return { ...actual, lookUpInvitation: vi.fn(), register: vi.fn() };
});

const auth = vi.hoisted(() => ({ startLocalSession: vi.fn() }));
vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => auth }));

const TOKEN = `burst_inv_${"ab".repeat(32)}`;
const tokens = {
  accessToken: "header.payload.signature",
  tokenType: "Bearer" as const,
  expiresIn: 900,
  refreshTokenExpiresIn: 604800,
};

function renderAt(path: string, mode: "invite" | "register") {
  window.history.replaceState(null, "", path);
  render(
    <MemoryRouter initialEntries={[path.split("#")[0]]}>
      <Routes>
        <Route path={mode === "invite" ? "/invite" : "/register"} element={<JoinPage mode={mode} />} />
        <Route path="/" element={<p>home</p>} />
        <Route path="/login" element={<p>login page</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

function fill(fields: Record<string, string>) {
  for (const [label, value] of Object.entries(fields)) {
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  }
}

const account = {
  Username: "dana",
  Password: "correct horse battery",
  "Password again": "correct horse battery",
};

beforeEach(() => {
  auth.startLocalSession.mockReset().mockResolvedValue(undefined);
  vi.mocked(local.lookUpInvitation)
    .mockReset()
    .mockResolvedValue({ role: "moderator", expiresAt: "2026-12-29T15:00:00Z" });
  vi.mocked(local.register).mockReset().mockResolvedValue(tokens);
});

afterEach(() => {
  delete window.__BURST_ENV__;
  window.history.replaceState(null, "", "/");
});

describe("an invitation link", () => {
  it("shows the role, takes the token out of the address, and creates the account", async () => {
    renderAt(`/invite#${TOKEN}`, "invite");
    await screen.findByText(/invited as a moderator/);
    expect(local.lookUpInvitation).toHaveBeenCalledWith(TOKEN);
    expect(window.location.hash).toBe("");

    fill({ ...account, "Display name (optional)": "Dana" });
    fireEvent.click(screen.getByRole("button", { name: "Create the account" }));
    await screen.findByText("home");
    expect(local.register).toHaveBeenCalledWith({
      invitationToken: TOKEN,
      username: "dana",
      password: "correct horse battery",
      displayName: "Dana",
      email: undefined,
    });
    expect(auth.startLocalSession).toHaveBeenCalledWith(tokens);
  });

  it("says so when the invitation cannot be used", async () => {
    vi.mocked(local.lookUpInvitation).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:invalid-credentials", title: "Unauthorized", status: 401 }),
    );
    renderAt(`/invite#${TOKEN}`, "invite");
    expect(await screen.findByRole("alert")).toHaveTextContent("invalid, used or expired");
    expect(screen.queryByLabelText("Password")).toBeNull();
  });

  it("without a token, is invalid at once", async () => {
    renderAt("/invite", "invite");
    expect(await screen.findByRole("alert")).toHaveTextContent("invalid, used or expired");
    expect(local.lookUpInvitation).not.toHaveBeenCalled();
  });

  it("used up meanwhile, says so on submit", async () => {
    vi.mocked(local.register).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:invalid-credentials", title: "Unauthorized", status: 401 }),
    );
    renderAt(`/invite#${TOKEN}`, "invite");
    await screen.findByText(/invited as a moderator/);
    fill(account);
    fireEvent.click(screen.getByRole("button", { name: "Create the account" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("invalid, used or expired");
  });

  it("checks the password before sending anything", async () => {
    renderAt(`/invite#${TOKEN}`, "invite");
    await screen.findByText(/invited as a moderator/);
    fill({ ...account, "Password again": "something else entirely" });
    fireEvent.click(screen.getByRole("button", { name: "Create the account" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The passwords do not match.");
    expect(local.register).not.toHaveBeenCalled();
  });
});

describe("open registration", () => {
  it("creates a member account without an invitation", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true", OPEN_REGISTRATION: "true" };
    renderAt("/register", "register");
    fill(account);
    fireEvent.click(screen.getByRole("button", { name: "Create the account" }));
    await screen.findByText("home");
    expect(local.lookUpInvitation).not.toHaveBeenCalled();
    expect(vi.mocked(local.register).mock.calls[0][0].invitationToken).toBeUndefined();
  });

  it("sends to sign-in when registration is closed", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    renderAt("/register", "register");
    await waitFor(() => expect(screen.getByText("login page")).toBeTruthy());
  });
});
