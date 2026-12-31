import { test as base, expect, type APIRequestContext, type BrowserContext, type Page } from "@playwright/test";
import { people, signInThroughApi, waitOutLimit, type Person } from "./people";

export { expect };

/** An API answer a test expects to fail, such as a refused sign-in. */
interface Expected {
  status: number;
  method: string;
  path: RegExp;
}

/**
 * Watches a page for the failures a person would not see: any API answer of
 * 400 or more that the test did not declare, any uncaught error, and anything
 * the Content-Security-Policy blocks. A client that sends a request the server
 * refuses fails the test even when the page hides it.
 */
function watch(page: Page, failures: string[], expected: Expected[]) {
  page.on("response", async (response) => {
    const url = new URL(response.url());
    if (!url.pathname.startsWith("/api/") || response.status() < 400) return;
    const method = response.request().method();
    if (expected.some((e) => e.status === response.status() && e.method === method && e.path.test(url.pathname))) {
      return;
    }
    const body = await response.text().catch(() => "");
    failures.push(`${method} ${url.pathname} answered ${response.status()}: ${body.slice(0, 200)}`);
  });
  page.on("pageerror", (error) => failures.push(`uncaught error: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error" && message.text().includes("Content Security Policy")) {
      failures.push(`blocked by the Content-Security-Policy: ${message.text().slice(0, 300)}`);
    }
  });
}

/**
 * Submits the login form and returns the server's answer. The gateway allows
 * 20 sign-ins a minute from one address; a refusal is waited out.
 */
export async function submitLogin(page: Page, username: string, password: string) {
  for (let attempt = 0; ; attempt++) {
    await page.goto("/login");
    await page.locator("#username").fill(username);
    await page.locator("#password").fill(password);
    const answer = page.waitForResponse((r) => r.request().method() === "POST" && r.url().endsWith("/api/auth/login"));
    await page.getByRole("button", { name: /^Sign in/ }).click();
    const response = await answer;
    if (response.status() !== 429 || attempt >= 8) return response;
    await waitOutLimit(retryAfter(response.headers()));
  }
}

/** Signs `person` in through the login form and waits for the app. */
export async function signInWithForm(page: Page, person: Person) {
  await submitLogin(page, person.username, person.password);
  await expect(page.getByTitle("Create channel")).toBeVisible({ timeout: 15_000 });
}

/** How long a 429 asks to wait, in milliseconds, within reason. */
export function retryAfter(headers: Record<string, string>): number {
  return Math.min(Math.max(Number(headers["retry-after"] ?? "10"), 1), 30) * 1000;
}

/**
 * Access tokens for the run, one sign-in per person: the gateway allows
 * 20 sign-ins a minute from one address, fewer than the tests open windows.
 */
class Tokens {
  private tokens = new Map<string, { token: string; until: number }>();

  constructor(private request: APIRequestContext) {}

  async of(person: Person): Promise<string> {
    const held = this.tokens.get(person.username);
    if (held && held.until > Date.now()) return held.token;
    const { accessToken, expiresIn } = await signInThroughApi(
      (url, options) => this.request.post(url, options),
      person.username,
      person.password,
    );
    // A minute of margin, so no token expires during a test.
    this.tokens.set(person.username, { token: accessToken, until: Date.now() + (expiresIn - 60) * 1000 });
    return accessToken;
  }

  forget(person: Person) {
    this.tokens.delete(person.username);
  }
}

/**
 * Opens the app in `page` signed in as `person`, with the access token the
 * client would hold after signing in. The sign-in form has its own tests.
 */
async function openAs(page: Page, tokens: Tokens, person: Person, path = "/") {
  const token = await tokens.of(person);
  await page.addInitScript((value) => sessionStorage.setItem("burst_access_token", value), token);
  await page.goto(path);
  await expect(page.getByTitle("Create channel")).toBeVisible({ timeout: 15_000 });
}

export interface Api {
  get: (path: string) => Promise<unknown>;
  post: (path: string, data?: unknown) => Promise<unknown>;
  patch: (path: string, data?: unknown) => Promise<unknown>;
}

interface Fixtures {
  people: ReturnType<typeof people>;
  /** Declares an API answer the test expects to fail. */
  expectApiError: (status: number, method: string, path: RegExp) => void;
  /** Opens the app in the test's page, signed in as `person`. */
  signIn: (page: Page, person: Person, path?: string) => Promise<void>;
  /** A window of its own, signed in as `person`, watched like `page`. */
  windowOf: (person: Person, path?: string) => Promise<Page>;
  /** The API as `person`, for setting up what a test is not about. */
  apiAs: (person: Person) => Promise<Api>;
}

export const test = base.extend<Fixtures & { failures: string[]; expected: Expected[] }, { tokens: Tokens }>({
  tokens: [
    async ({ playwright }, use, workerInfo) => {
      const request = await playwright.request.newContext({ baseURL: workerInfo.project.use.baseURL });
      await use(new Tokens(request));
      await request.dispose();
    },
    { scope: "worker" },
  ],
  // Torn down last, after every window has closed.
  failures: [
    async ({}, use) => {
      const failures: string[] = [];
      await use(failures);
      expect(failures, "API answers and errors the person would not see").toEqual([]);
    },
    { auto: true },
  ],
  expected: async ({}, use) => {
    await use([
      // The client tries to resume a session from its cookie before anyone
      // has signed in.
      { status: 401, method: "POST", path: /^\/api\/auth\/refresh$/ },
      // The gateway's limit on sign-ins, which signInWithForm waits out.
      { status: 429, method: "POST", path: /^\/api\/auth\/login$/ },
    ]);
  },
  people: async ({}, use) => {
    await use(people());
  },
  expectApiError: async ({ expected }, use) => {
    await use((status, method, path) => expected.push({ status, method, path }));
  },
  page: async ({ page, failures, expected }, use) => {
    watch(page, failures, expected);
    await use(page);
  },
  signIn: async ({ tokens }, use) => {
    await use((page, person, path) => openAs(page, tokens, person, path));
  },
  windowOf: async ({ browser, failures, expected, tokens }, use) => {
    const contexts: BrowserContext[] = [];
    await use(async (person, path) => {
      const context = await browser.newContext();
      contexts.push(context);
      const page = await context.newPage();
      watch(page, failures, expected);
      await openAs(page, tokens, person, path);
      return page;
    });
    for (const context of contexts) await context.close();
  },
  apiAs: async ({ playwright, baseURL, tokens }, use) => {
    const contexts: APIRequestContext[] = [];
    await use(async (person) => {
      const request = await playwright.request.newContext({ baseURL });
      contexts.push(request);
      const headers = { Authorization: `Bearer ${await tokens.of(person)}` };
      const check = async (method: string, path: string, response: Awaited<ReturnType<APIRequestContext["get"]>>) => {
        expect(response.ok(), `${method} ${path}: ${response.status()} ${await response.text()}`).toBeTruthy();
        return response.status() === 204 ? null : response.json();
      };
      return {
        get: async (path) => check("GET", path, await request.get(`/api${path}`, { headers })),
        post: async (path, data) => check("POST", path, await request.post(`/api${path}`, { headers, data })),
        patch: async (path, data) => check("PATCH", path, await request.patch(`/api${path}`, { headers, data })),
      };
    });
    for (const context of contexts) await context.dispose();
  },
});

/** A name unique to this test, for channels and messages. */
export function unique(prefix: string): string {
  return `${prefix}-${Date.now().toString(36)}${Math.floor(Math.random() * 1000)}`;
}

/**
 * A public channel created by `owner` with `members` in it, through the API:
 * set-up for the tests that are not about creating channels.
 */
export async function channelWith(
  apiAs: (person: Person) => Promise<Api>,
  owner: Person,
  members: Person[],
  prefix = "room",
): Promise<{ id: string; name: string }> {
  const name = unique(prefix);
  const channel = (await (await apiAs(owner)).post("/channels", { name, kind: "public" })) as { id: string };
  for (const member of members) await (await apiAs(member)).post(`/channels/${channel.id}/members`);
  return { id: channel.id, name };
}

/** A member of their own, created by `admin`, for tests that change a person. */
export async function newcomer(apiAs: (person: Person) => Promise<Api>, admin: Person, prefix = "erin"): Promise<Person> {
  const username = unique(prefix);
  const person = { username, displayName: `Erin ${username.slice(prefix.length + 1)}`, password: "erin's first passphrase" };
  await (await apiAs(admin)).post("/admin/users", { ...person, role: "member" });
  return person;
}

/** Types `text` in the composer and sends it. */
export async function send(page: Page, text: string) {
  await page.getByLabel("Message input").fill(text);
  await page.getByLabel("Send message").click();
}

/** The message whose text contains `text`, in the channel's message list. */
export function message(page: Page, text: string) {
  return page.getByRole("log", { name: "Messages" }).getByRole("listitem").filter({ hasText: text });
}

/** The channel named `name` in the sidebar, with its unread count if any. */
export function sidebarChannel(page: Page, name: string) {
  // A private channel's lock announces it: "Private name".
  return page.getByRole("navigation").getByRole("button", { name: new RegExp(`^(Private )?${name}( \\d+)?$`) });
}
