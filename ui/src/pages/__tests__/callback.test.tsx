import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { CallbackPage } from "../callback";
import { ApiError, NOT_IN_REQUIRED_GROUP } from "../../lib/api/client";
import * as oidc from "../../lib/auth/oidc";

vi.mock("../../lib/auth/oidc", () => ({
  getOidcConfig: vi.fn(),
  exchangeCodeForToken: vi.fn(),
}));

const auth = vi.hoisted(() => ({ loginWithToken: vi.fn() }));
vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => auth }));

function renderCallback() {
  render(
    <MemoryRouter initialEntries={["/callback"]}>
      <Routes>
        <Route path="/callback" element={<CallbackPage />} />
        <Route path="/" element={<p>home</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  window.history.replaceState(null, "", "/callback?code=abc&state=s1");
  sessionStorage.setItem("oidc_state", "s1");
  vi.mocked(oidc.getOidcConfig).mockReset().mockReturnValue({
    authority: "https://id.example",
    clientId: "burst",
    redirectUri: "https://chat.example/callback",
    scope: "openid",
  } as ReturnType<typeof oidc.getOidcConfig>);
  vi.mocked(oidc.exchangeCodeForToken).mockReset().mockResolvedValue("token");
  auth.loginWithToken.mockReset().mockResolvedValue(undefined);
});

describe("the sign-in callback", () => {
  it("signs in and goes home", async () => {
    renderCallback();
    await screen.findByText("home");
    expect(auth.loginWithToken).toHaveBeenCalledWith("token");
  });

  it("says so when the account is in none of the required groups", async () => {
    auth.loginWithToken.mockRejectedValue(
      new ApiError({
        type: NOT_IN_REQUIRED_GROUP,
        title: "Not in a required group",
        status: 403,
        detail: "Your account is not in a group allowed to use this instance.",
      }),
    );
    renderCallback();
    await screen.findByText("No access to this instance");
    expect(screen.getByText(/Ask your administrator for access/)).toBeTruthy();
    expect(screen.queryByText("Authentication Failed")).toBeNull();
  });

  it("shows the server's reason for any other refusal", async () => {
    auth.loginWithToken.mockRejectedValue(
      new ApiError({ type: "urn:burst:error:unauthorized", title: "Unauthorized", status: 401, detail: "Token expired" }),
    );
    renderCallback();
    await screen.findByText("Authentication Failed");
    expect(screen.getByText("Token expired")).toBeTruthy();
  });
});
