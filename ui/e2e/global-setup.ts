import { request } from "@playwright/test";
import { PASSWORD, RUN_ENV, people, signInThroughApi } from "./people";

/**
 * Creates this run's people with the admin's account: alice an admin, bob,
 * carol and dave members, each named with the run's id so runs never collide.
 * The gateway allows each person 300 requests a minute, so the flows share
 * the work among them.
 */
export default async function globalSetup(): Promise<void> {
  process.env[RUN_ENV] ??= Date.now().toString(36);
  const baseURL = process.env.E2E_BASE_URL ?? "http://localhost:8080";
  const username = process.env.E2E_ADMIN_USERNAME;
  const password = process.env.E2E_ADMIN_PASSWORD;
  if (!username || !password) {
    throw new Error("set E2E_ADMIN_USERNAME and E2E_ADMIN_PASSWORD to an admin's Burst account");
  }

  const api = await request.newContext({ baseURL });
  const { accessToken } = await signInThroughApi((url, options) => api.post(url, options), username, password);

  const all = people();
  for (const [name, role] of [
    ["alice", "admin"],
    ["bob", "member"],
    ["carol", "member"],
    ["dave", "member"],
  ] as const) {
    const person = all[name];
    const created = await api.post("/api/admin/users", {
      headers: { Authorization: `Bearer ${accessToken}` },
      data: { username: person.username, displayName: person.displayName, password: PASSWORD, role },
    });
    if (!created.ok()) throw new Error(`cannot create ${person.username}: ${created.status()} ${await created.text()}`);
  }
  await api.dispose();
}
