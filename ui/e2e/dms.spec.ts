import {test, expect, message, send, unique } from "./fixtures";

test.describe("direct messages", () => {
  test("a member starts a direct message, and the other reads it", async ({ page, people, windowOf, signIn }) => {
    await signIn(page, people.bob);
    await page.getByTitle("New direct message").click();
    const dialog = page.getByRole("dialog", { name: "New Direct Message" });
    await dialog.getByRole("button", { name: new RegExp(people.carol.displayName) }).click();
    await dialog.getByRole("button", { name: "Start DM" }).click();
    await expect(page).toHaveURL(/\/channels\/ch_/);
    const text = unique("psst");
    await send(page, text);
    await expect(message(page, text)).toBeVisible();

    const carol = await windowOf(people.carol);
    await carol.getByRole("navigation").getByRole("button", { name: new RegExp(people.bob.displayName) }).click();
    await expect(message(carol, text)).toBeVisible();
  });

  test("a member starts a group conversation with two others", async ({ page, people, signIn }) => {
    await signIn(page, people.bob);
    await page.getByTitle("New direct message").click();
    const dialog = page.getByRole("dialog", { name: "New Direct Message" });
    await dialog.getByRole("button", { name: new RegExp(people.carol.displayName) }).click();
    await dialog.getByRole("button", { name: new RegExp(people.alice.displayName) }).click();
    await dialog.getByRole("button", { name: "Start Group DM" }).click();
    await expect(page).toHaveURL(/\/channels\/ch_/);
    const text = unique("all three");
    await send(page, text);
    await expect(message(page, text)).toBeVisible();
  });
});
