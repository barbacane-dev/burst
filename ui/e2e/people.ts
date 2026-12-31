/** The people of a run. The run's id comes from global setup. */

import { test } from "@playwright/test";

export const RUN_ENV = "E2E_RUN";
export const PASSWORD = "e2e passphrase for burst";

export interface Person {
  username: string;
  displayName: string;
  password: string;
}

function person(name: string): Person {
  const run = process.env[RUN_ENV];
  if (!run) throw new Error(`${RUN_ENV} is unset: run the tests through Playwright's global setup`);
  return {
    username: `${name}-${run}`,
    displayName: `${name[0].toUpperCase()}${name.slice(1)} ${run}`,
    password: PASSWORD,
  };
}

/** Who global setup creates, and their roles. */
export const CAST = [
  ["alice", "admin"],
  ["bob", "member"],
  ["carol", "member"],
  ["dave", "member"],
  ["ed", "member"],
  ["fay", "member"],
  ["gil", "member"],
  ["hal", "member"],
] as const;

type Name = (typeof CAST)[number][0];

export function people(): Record<Name, Person> {
  return Object.fromEntries(CAST.map(([name]) => [name, person(name)])) as Record<Name, Person>;
}

/**
 * Signs in through the API, waiting out the gateway's limit of 20 sign-ins a
 * minute from one address when an earlier step used it up.
 */
export async function signInThroughApi(
  post: (url: string, options: { data: unknown }) => Promise<{ status(): number; headers(): Record<string, string>; text(): Promise<string>; json(): Promise<unknown> }>,
  username: string,
  password: string,
): Promise<{ accessToken: string; expiresIn: number }> {
  for (let attempt = 0; ; attempt++) {
    const login = await post("/api/auth/login", { data: { username, password } });
    if (login.status() === 429 && attempt < 8) {
      const wait = Number(login.headers()["retry-after"] ?? "10");
      await waitOutLimit(Math.min(Math.max(wait, 1), 30) * 1000);
      continue;
    }
    if (login.status() !== 200) throw new Error(`${username} cannot sign in: ${login.status()} ${await login.text()}`);
    return (await login.json()) as { accessToken: string; expiresIn: number };
  }
}

/**
 * Waits `ms` for the gateway's limit to pass, and adds the wait to the running
 * test's time budget: a test that waits here has not become slow.
 */
export async function waitOutLimit(ms: number) {
  try {
    const info = test.info();
    if (info.timeout > 0) info.setTimeout(info.timeout + ms);
  } catch {
    // Outside a test, in global setup: there is no budget to extend.
  }
  await new Promise((resolve) => setTimeout(resolve, ms));
}
