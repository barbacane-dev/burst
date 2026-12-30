import { test, expect, signInWithForm, submitLogin } from "./fixtures";

test.describe("signing in", () => {
  test("a member signs in, stays signed in across a reload, and signs out", async ({ page, people }) => {
    await signInWithForm(page, people.bob);
    await page.reload();
    await expect(page.getByTitle("Create channel")).toBeVisible();

    await page.getByTitle("Log out").click();
    await expect(page).toHaveURL(/\/login$/);
    await page.goto("/settings");
    await expect(page).toHaveURL(/\/login$/);
  });

  test("a wrong password is refused with a message", async ({ page, people, expectApiError }) => {
    expectApiError(401, "POST", /^\/api\/auth\/login$/);
    const answer = await submitLogin(page, people.bob.username, "not the password at all");
    expect(answer.status()).toBe(401);
    await expect(page.getByRole("alert").or(page.getByText(/invalid|incorrect|wrong/i)).first()).toBeVisible();
    await expect(page).toHaveURL(/\/login$/);
  });

  test("someone joins with an invitation an admin made", async ({ page, people, browser }) => {
    await signInWithForm(page, people.alice);
    await page.goto("/admin");
    await page.getByRole("button", { name: /^Invitations$/ }).click();
    await page.getByRole("button", { name: "Invite", exact: true }).click();
    const link = await page.getByLabel("Invitation link").inputValue();
    expect(link).toContain("/invite#");

    const guest = await browser.newContext();
    const newcomer = await guest.newPage();
    await newcomer.goto(link);
    const username = `dana-${Date.now().toString(36)}`;
    await newcomer.locator("#username").fill(username);
    await newcomer.locator("#password").fill("dana's own passphrase");
    await newcomer.locator("#password-confirmation").fill("dana's own passphrase");
    await newcomer.getByRole("button", { name: "Create the account" }).click();
    await expect(newcomer.getByTitle("Create channel")).toBeVisible({ timeout: 15_000 });
    await guest.close();
  });
});
