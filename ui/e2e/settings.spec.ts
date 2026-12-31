import { test, expect, newcomer, signInWithForm } from "./fixtures";

test.describe("settings", () => {
  test("a member changes their display name, shown in the sidebar", async ({ page, people, apiAs, signIn }) => {
    const erin = await newcomer(apiAs, people.alice);
    await signIn(page, erin, "/settings");
    const renamed = `${erin.displayName} the Great`;
    await page.getByLabel("Display name").fill(renamed);
    await page.getByRole("button", { name: "Save changes" }).click();
    await expect(page.getByText("Saved")).toBeVisible();
    await expect(page.getByRole("complementary").first().getByText(renamed)).toBeVisible();
  });

  test("a member sets a status and clears it", async ({ page, people, signIn }) => {
    await signIn(page, people.carol, "/settings");
    await page.getByLabel("Status text").fill("Out for lunch");
    await page.getByRole("button", { name: "Set status" }).click();
    await expect(page.getByRole("button", { name: "Clear status" })).toBeVisible();
    await page.getByRole("button", { name: "Clear status" }).click();
    await expect(page.getByRole("button", { name: "Clear status" })).toHaveCount(0);
  });

  test("a member pauses notifications and resumes them", async ({ page, people, signIn }) => {
    await signIn(page, people.carol, "/settings");
    await page.getByRole("button", { name: "30 minutes" }).click();
    await expect(page.getByText(/Notifications paused until/)).toBeVisible();
    await page.getByRole("button", { name: "Resume notifications" }).click();
    await expect(page.getByText(/Notifications paused until/)).toHaveCount(0);
  });

  test("the theme chosen stays after a reload", async ({ page, people, signIn }) => {
    await signIn(page, people.carol, "/settings");
    await page.getByRole("button", { name: "Dark", exact: true }).click();
    await expect(page.locator("html")).toHaveClass(/dark/);
    await page.reload();
    await expect(page.locator("html")).toHaveClass(/dark/);
    await page.getByRole("button", { name: "Light", exact: true }).click();
    await expect(page.locator("html")).not.toHaveClass(/dark/);
  });

  test("a member changes their password and signs in with the new one", async ({ page, people, apiAs }) => {
    const erin = await newcomer(apiAs, people.alice);
    await signInWithForm(page, erin);
    await page.goto("/settings");
    await page.getByLabel("Current password").fill(erin.password);
    await page.getByLabel("New password").fill("erin's second passphrase");
    await page.getByRole("button", { name: "Change password" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Password changed" })).toBeVisible();

    await page.getByTitle("Log out").click();
    await signInWithForm(page, { ...erin, password: "erin's second passphrase" });
  });
});
