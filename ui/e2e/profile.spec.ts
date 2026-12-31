import { expect, test, channelWith, message, unique } from "./fixtures";

test.describe("profile card", () => {
  test("a member opens another's card from a message, and messages them from it", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.ed, [people.fay]);
    const text = unique("who wrote this");
    await (await apiAs(people.fay)).post(`/channels/${room.id}/messages`, { content: text });

    await signIn(page, people.ed);
    await page.goto(`/channels/${room.id}`);
    await message(page, text).getByRole("button", { name: people.fay.displayName, exact: true }).click();
    const card = page.getByRole("dialog", { name: people.fay.displayName });
    await expect(card).toContainText(`@${people.fay.username}`);

    await card.getByRole("button", { name: "Message" }).click();
    await expect(card).toBeHidden();
    await expect(page).not.toHaveURL(new RegExp(`/channels/${room.id}$`));
    await expect(page.getByRole("heading", { level: 2, name: people.fay.displayName, exact: true })).toBeVisible();
  });

  test("a member opens a card from the channel's member list", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.gil, [people.hal]);

    await signIn(page, people.gil);
    await page.goto(`/channels/${room.id}`);
    await page.getByLabel("Toggle members").click();
    await page
      .getByRole("complementary", { name: "Channel members" })
      .getByRole("button", { name: `Profile of ${people.hal.displayName}` })
      .click();
    await expect(page.getByRole("dialog", { name: people.hal.displayName })).toContainText(`@${people.hal.username}`);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
  });
});
