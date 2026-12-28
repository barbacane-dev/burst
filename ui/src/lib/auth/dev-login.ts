/**
 * Development sign-in through the mock identity provider's password grant,
 * which `vite.config.ts` proxies at `/oauth`. Production builds leave it out:
 * the login page reaches it only when `import.meta.env.DEV` is true.
 */

import type { TokenResponse } from "../api/types";

export async function mockProviderToken(username: string, password: string): Promise<string> {
  const response = await fetch("/oauth/burst/token", {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      grant_type: "password",
      username,
      password,
      client_id: "burst",
      scope: "openid",
    }),
  });
  if (!response.ok) {
    throw new Error("The mock identity provider refused the sign-in");
  }
  const data: TokenResponse = await response.json();
  return data.access_token;
}
