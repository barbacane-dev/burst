import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, act } from "@testing-library/react";
import { useState } from "react";
import { wsClient } from "../../ws/client";
import { AuthProvider } from "../context";
import { useAuth } from "../use-auth";
import * as client from "../../api/client";

vi.spyOn(wsClient, "on").mockImplementation(() => () => {});
vi.spyOn(wsClient, "connect").mockImplementation(() => {});
vi.spyOn(wsClient, "disconnect").mockImplementation(() => {});

vi.mock("../../api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../api/client")>();
  return { ...actual, getAccessToken: vi.fn(), setAccessToken: vi.fn(), apiFetch: vi.fn() };
});

function SignIn() {
  const { user, loginWithToken } = useAuth();
  const [refused, setRefused] = useState(false);
  return (
    <>
      <p>{user ? `signed in as ${user.username}` : "signed out"}</p>
      {refused && <p>refused</p>}
      <button onClick={() => void loginWithToken("provider-token").catch(() => setRefused(true))}>
        sign in
      </button>
    </>
  );
}

beforeEach(() => {
  vi.mocked(client.getAccessToken).mockReset().mockReturnValue(null);
  vi.mocked(client.setAccessToken).mockReset();
  vi.mocked(client.apiFetch).mockReset();
  vi.mocked(wsClient.disconnect).mockClear();
});

describe("signing in with a provider's token", () => {
  it("does not keep a token the server refuses", async () => {
    vi.mocked(client.apiFetch).mockRejectedValue(
      new client.ApiError({ type: client.NOT_IN_REQUIRED_GROUP, title: "Not in a required group", status: 403 }),
    );
    render(
      <AuthProvider>
        <SignIn />
      </AuthProvider>,
    );
    await act(async () => screen.getByText("sign in").click());
    await screen.findByText("refused");
    expect(screen.getByText("signed out")).toBeTruthy();
    expect(client.setAccessToken).toHaveBeenLastCalledWith(null);
    expect(wsClient.disconnect).toHaveBeenCalled();
  });
});
