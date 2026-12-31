import { test, expect, newcomer, retryAfter, signInWithForm, unique } from "./fixtures";

test.describe("administration", () => {
  test("an admin creates an account, which signs in", async ({ page, people, signIn, browser }) => {
    await signIn(page, people.alice, "/admin");
    const username = unique("frank");
    await page.getByRole("button", { name: "Create user" }).click();
    await page.getByLabel("Username").fill(username);
    await page.getByLabel("Password").fill("frank's own passphrase");
    await page.getByRole("button", { name: "Create", exact: true }).click();
    await expect(page.getByText(`@${username}`, { exact: true })).toBeVisible();

    const context = await browser.newContext();
    const frank = await context.newPage();
    await signInWithForm(frank, { username, displayName: username, password: "frank's own passphrase" });
    await context.close();
  });

  test("an admin gives someone a new password", async ({ page, people, apiAs, signIn, browser }) => {
    const erin = await newcomer(apiAs, people.alice);
    await signIn(page, people.alice, "/admin");
    const row = page.locator("div.rounded-lg").filter({ hasText: `@${erin.username}` });
    await row.getByRole("button", { name: "Reset password", exact: true }).click();
    await page.getByLabel(`New password for @${erin.username}`).fill("a password from the admin");
    await page.getByRole("button", { name: "Set password", exact: true }).click();
    await expect(page.getByRole("status").first()).toBeVisible();

    const context = await browser.newContext();
    const signedIn = await context.newPage();
    await signInWithForm(signedIn, { ...erin, password: "a password from the admin" });
    await context.close();
  });

  test("a deactivated account cannot sign in", async ({ page, people, apiAs, signIn, expectApiError }) => {
    expectApiError(401, "POST", /^\/api\/auth\/login$/);
    const erin = await newcomer(apiAs, people.alice);
    await signIn(page, people.alice, "/admin");
    const row = page.locator("div.rounded-lg").filter({ hasText: `@${erin.username}` });
    await row.getByRole("button", { name: "Deactivate" }).click();
    await expect(row.getByText("Deactivated")).toBeVisible();

    let login = await page.request.post("/api/auth/login", { data: { username: erin.username, password: erin.password } });
    while (login.status() === 429) {
      await page.waitForTimeout(retryAfter(login.headers()));
      login = await page.request.post("/api/auth/login", { data: { username: erin.username, password: erin.password } });
    }
    expect(login.status()).toBe(401);
  });

  test("the audit log records what admins did", async ({ page, people, apiAs, signIn }) => {
    await newcomer(apiAs, people.alice);
    await signIn(page, people.alice, "/admin");
    await page.getByRole("button", { name: "Audit Log" }).click();
    await expect(page.getByText(/user\.created/).first()).toBeVisible();
  });

  test("an admin exports a channel and downloads the archive", async ({ page, people, apiAs, signIn }) => {
    const name = unique("export");
    const channel = (await (await apiAs(people.alice)).post("/channels", { name, kind: "public" })) as { id: string };
    await (await apiAs(people.alice)).post(`/channels/${channel.id}/messages`, { content: "for the record" });

    await signIn(page, people.alice, "/admin");
    await page.getByRole("button", { name: "Exports" }).click();
    await page.getByLabel("What to export").selectOption({ label: `#${name}` });
    await page.getByRole("button", { name: "Start export" }).click();
    const ready = page.getByText("Ready").first();
    await expect(ready).toBeVisible({ timeout: 20_000 });
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download" }).first().click();
    expect((await download).suggestedFilename()).toMatch(/\.zip$/);
  });
});
