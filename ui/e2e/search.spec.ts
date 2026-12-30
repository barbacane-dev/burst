import {test, expect, channelWith, message, unique } from "./fixtures";

test.describe("search", () => {
  test("a member finds a message and opens it in its channel", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.dave, [people.carol]);
    const word = unique("zebra");
    await (await apiAs(people.dave)).post(`/channels/${room.id}/messages`, { content: `the ${word} crossed` });

    await signIn(page, people.carol);
    await page.getByTitle("Search messages (Cmd+K)").click();
    await page.getByPlaceholder("Search messages...").fill(word);
    await page.getByRole("button", { name: new RegExp(word) }).first().click();
    await expect(page).toHaveURL(new RegExp(`/channels/${room.id}`));
    await expect(message(page, word)).toBeVisible();
  });
});
