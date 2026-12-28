import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, act } from "@testing-library/react";
import { wsClient } from "../../ws/client";
import { AuthProvider } from "../context";
import { useAuth } from "../use-auth";
import * as client from "../../api/client";
import * as local from "../local";

vi.spyOn(wsClient, "on").mockImplementation(() => () => {});
vi.spyOn(wsClient, "connect").mockImplementation(() => {});
vi.spyOn(wsClient, "startHeartbeat").mockImplementation(() => () => {});

vi.mock("../../api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../api/client")>();
  return { ...actual, getAccessToken: vi.fn(), setAccessToken: vi.fn(), apiFetch: vi.fn() };
});
vi.mock("../local", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../local")>();
  return { ...actual, refreshSession: vi.fn(), signOut: vi.fn() };
});

const alice = {
  id: "usr_alice",
  username: "alice",
  displayName: "Alice",
  role: "admin",
  status: "online",
  isBot: false,
  createdAt: "2026-01-01T00:00:00Z",
};

const tokens = {
  accessToken: "fresh",
  tokenType: "Bearer" as const,
  expiresIn: 900,
  refreshTokenExpiresIn: 604800,
};

function Who() {
  const { user, isLoading, startLocalSession } = useAuth();
  if (isLoading) return <p>loading</p>;
  return (
    <>
      <p>{user ? `signed in as ${user.username}` : "signed out"}</p>
      <button onClick={() => void startLocalSession({ ...tokens, expiresIn: 120 })}>start</button>
    </>
  );
}

function renderProvider() {
  render(
    <AuthProvider>
      <Who />
    </AuthProvider>,
  );
}

beforeEach(() => {
  vi.mocked(client.getAccessToken).mockReset().mockReturnValue(null);
  vi.mocked(client.setAccessToken).mockReset();
  vi.mocked(client.apiFetch).mockReset().mockResolvedValue(alice);
  vi.mocked(local.refreshSession).mockReset().mockResolvedValue(tokens);
  localStorage.clear();
  window.__BURST_ENV__ = { LOCAL_ACCOUNTS: "true" };
});

afterEach(() => {
  vi.useRealTimers();
  delete window.__BURST_ENV__;
});

describe("a Burst session", () => {
  it("resumes from its refresh cookie when the page loads", async () => {
    localStorage.setItem("burst_local_session", "true");
    renderProvider();
    await screen.findByText("signed in as alice");
    expect(local.refreshSession).toHaveBeenCalledOnce();
    expect(client.setAccessToken).toHaveBeenCalledWith("fresh");
    expect(client.apiFetch).toHaveBeenCalledWith("/users/me");
  });

  it("signs out when its session has ended", async () => {
    localStorage.setItem("burst_local_session", "true");
    vi.mocked(local.refreshSession).mockResolvedValue(null);
    renderProvider();
    await screen.findByText("signed out");
    expect(client.apiFetch).not.toHaveBeenCalled();
  });

  it("is not looked for in a browser that never signed in with one", async () => {
    renderProvider();
    await screen.findByText("signed out");
    expect(local.refreshSession).not.toHaveBeenCalled();
  });

  it("refreshes a minute before its access token expires", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    localStorage.setItem("burst_local_session", "true");
    vi.mocked(local.refreshSession).mockResolvedValue(null);
    renderProvider();
    await screen.findByText("signed out");
    vi.mocked(local.refreshSession).mockReset().mockResolvedValue(tokens);

    await act(async () => screen.getByText("start").click());
    await screen.findByText("signed in as alice");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(59_000);
    });
    expect(local.refreshSession).not.toHaveBeenCalled();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(local.refreshSession).toHaveBeenCalledOnce();
  });
});
