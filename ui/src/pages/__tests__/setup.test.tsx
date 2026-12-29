import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { SetupPage } from "../setup";
import * as local from "../../lib/auth/local";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/auth/local", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/auth/local")>();
  return { ...actual, isBootstrapAvailable: vi.fn(), bootstrap: vi.fn() };
});

const auth = vi.hoisted(() => ({ startLocalSession: vi.fn() }));
vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => auth }));

const tokens = {
  accessToken: "header.payload.signature",
  tokenType: "Bearer" as const,
  expiresIn: 900,
  refreshTokenExpiresIn: 604800,
};

function renderSetup() {
  render(
    <MemoryRouter initialEntries={["/setup"]}>
      <Routes>
        <Route path="/setup" element={<SetupPage />} />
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

const complete = {
  "Setup token": "  burst_st_0123456789abcdef0123456789abcdef  ",
  Username: "alice",
  Password: "correct horse battery",
  "Password again": "correct horse battery",
};

function create() {
  fireEvent.click(screen.getByRole("button", { name: "Create the admin" }));
}

beforeEach(() => {
  auth.startLocalSession.mockReset().mockResolvedValue(undefined);
  vi.mocked(local.isBootstrapAvailable).mockReset().mockResolvedValue(true);
  vi.mocked(local.bootstrap).mockReset().mockResolvedValue(tokens);
});

describe("the setup page", () => {
  it("creates the first admin and starts their session", async () => {
    renderSetup();
    fill(complete);
    create();
    await screen.findByText("home");
    expect(local.bootstrap).toHaveBeenCalledWith({
      setupToken: "burst_st_0123456789abcdef0123456789abcdef",
      username: "alice",
      password: "correct horse battery",
      displayName: undefined,
      email: undefined,
    });
    expect(auth.startLocalSession).toHaveBeenCalledWith(tokens);
  });

  it("checks the password before sending anything", async () => {
    renderSetup();
    fill({ ...complete, "Password again": "something else entirely" });
    create();
    expect(await screen.findByRole("alert")).toHaveTextContent("The passwords do not match.");
    fill({ ...complete, Password: "short", "Password again": "short" });
    create();
    expect(await screen.findByRole("alert")).toHaveTextContent("at least 12 characters");
    expect(local.bootstrap).not.toHaveBeenCalled();
  });

  it("says when the setup token does not match", async () => {
    vi.mocked(local.bootstrap).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:invalid-credentials", title: "Unauthorized", status: 401, detail: "Invalid setup token" }),
    );
    renderSetup();
    fill(complete);
    create();
    expect(await screen.findByRole("alert")).toHaveTextContent("The setup token does not match");
    expect(auth.startLocalSession).not.toHaveBeenCalled();
  });

  it("points to sign-in when the instance already has users", async () => {
    vi.mocked(local.bootstrap).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:conflict", title: "Conflict", status: 409 }),
    );
    renderSetup();
    fill(complete);
    create();
    expect(await screen.findByRole("alert")).toHaveTextContent("This instance already has users.");
    expect(screen.getByRole("link", { name: "Sign in" })).toHaveAttribute("href", "/login");
  });

  it("sends an instance with users to the login page", async () => {
    vi.mocked(local.isBootstrapAvailable).mockResolvedValue(false);
    renderSetup();
    await screen.findByText("login page");
  });
});
