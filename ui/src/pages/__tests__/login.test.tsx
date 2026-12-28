import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { LoginPage } from "../login";
import * as local from "../../lib/auth/local";
import * as devLogin from "../../lib/auth/dev-login";

vi.mock("../../lib/auth/local", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/auth/local")>();
  return { ...actual, isBootstrapAvailable: vi.fn() };
});
vi.mock("../../lib/auth/dev-login", () => ({ mockProviderToken: vi.fn() }));

const auth = vi.hoisted(() => ({ login: vi.fn(), loginWithToken: vi.fn() }));
vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => auth }));

function renderLogin() {
  render(
    <MemoryRouter initialEntries={["/login"]}>
      <Routes>
        <Route path="/login" element={<LoginPage />} />
        <Route path="/" element={<p>home</p>} />
        <Route path="/setup" element={<p>setup page</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

function submit(username: string, password: string) {
  fireEvent.change(screen.getByLabelText(/^Username/), { target: { value: username } });
  fireEvent.change(screen.getByLabelText("Password"), { target: { value: password } });
  fireEvent.click(screen.getByRole("button", { name: /sign in/i }));
}

beforeEach(() => {
  auth.login.mockReset().mockResolvedValue(undefined);
  auth.loginWithToken.mockReset().mockResolvedValue(undefined);
  vi.mocked(local.isBootstrapAvailable).mockReset().mockResolvedValue(false);
  vi.mocked(devLogin.mockProviderToken).mockReset().mockResolvedValue("mock-token");
});

afterEach(() => {
  delete window.__BURST_ENV__;
  vi.unstubAllEnvs();
});

describe("the login page", () => {
  it("signs in with a Burst account when the instance offers them", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    renderLogin();
    submit("alice", "correct horse battery");
    await screen.findByText("home");
    expect(auth.login).toHaveBeenCalledWith("alice", "correct horse battery");
    expect(devLogin.mockProviderToken).not.toHaveBeenCalled();
    expect(screen.queryByText(/mock identity provider/)).toBeNull();
  });

  it("shows the server's reason when a sign-in is refused", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    const { ApiError } = await import("../../lib/api/client");
    auth.login.mockRejectedValue(
      new ApiError({ type: "urn:burst:error:invalid-credentials", title: "Unauthorized", status: 401, detail: "Invalid username or password" }),
    );
    renderLogin();
    submit("alice", "wrong");
    await screen.findByText("Invalid username or password");
  });

  it("sends a new instance to its setup page", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    vi.mocked(local.isBootstrapAvailable).mockResolvedValue(true);
    renderLogin();
    await screen.findByText("setup page");
  });

  it("does not look for a setup without Burst accounts", async () => {
    renderLogin();
    await waitFor(() => expect(screen.getByRole("button", { name: /sign in/i })).toBeTruthy());
    expect(local.isBootstrapAvailable).not.toHaveBeenCalled();
  });

  it("signs in through the mock identity provider in development", async () => {
    renderLogin();
    expect(screen.getByText(/mock identity provider/)).toBeTruthy();
    submit("alice", "password");
    await screen.findByText("home");
    expect(devLogin.mockProviderToken).toHaveBeenCalledWith("alice", "password");
    expect(auth.loginWithToken).toHaveBeenCalledWith("mock-token");
    expect(auth.login).not.toHaveBeenCalled();
  });

  it("offers no form in a production build without Burst accounts", () => {
    vi.stubEnv("DEV", false);
    window.__BURST_ENV__ = { OIDC_AUTHORITY: "https://id.example", OIDC_CLIENT_ID: "burst" };
    renderLogin();
    expect(screen.getByRole("button", { name: /sign in with sso/i })).toBeTruthy();
    expect(screen.queryByLabelText("Password")).toBeNull();
  });

  it("offers to create an account only while registration is open", async () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
    renderLogin();
    expect(screen.queryByRole("link", { name: "Create one" })).toBeNull();
  });

  it("links to registration when it is open", () => {
    window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true", OPEN_REGISTRATION: "true" };
    renderLogin();
    expect(screen.getByRole("link", { name: "Create one" })).toHaveAttribute("href", "/register");
  });

  it("says so when no sign-in method is configured", () => {
    vi.stubEnv("DEV", false);
    renderLogin();
    expect(screen.getByText(/no sign-in method configured/)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
