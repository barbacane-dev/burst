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

  test("a result shows the message's text, without its formatting, and its tags as text", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.gil, [people.hal]);
    const word = unique("okapi");
    const tag = "<img src=x onerror=window.snippetRan=String(1)>";
    await (await apiAs(people.gil)).post(`/channels/${room.id}/messages`, {
      content: `**Plan** for ${word} ${tag} later\n\n- \`deploy\` tomorrow`,
    });

    await signIn(page, people.hal);
    await page.getByTitle("Search messages (Cmd+K)").click();
    await page.getByPlaceholder("Search messages...").fill(word);
    const found = page.getByRole("button", { name: new RegExp(word) }).first();
    await expect(found).toContainText(`Plan for ${word} ${tag} later · deploy tomorrow`);
    await expect(found.locator("mark").first()).toContainText("okapi");
    await expect(found.locator("img")).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { snippetRan?: string }).snippetRan)).toBeUndefined();
  });
});
