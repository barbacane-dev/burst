import { expect, test, channelWith, message, sidebarChannel, unique } from "./fixtures";

const PHONE = { width: 390, height: 844 };

test.describe("on a phone", () => {
  test.use({ viewport: PHONE, hasTouch: true });

  test("the channel list is the home screen, and a channel opens over it with a way back", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.ed, [people.fay]);
    const text = unique("from the train");
    await (await apiAs(people.fay)).post(`/channels/${room.id}/messages`, { content: text });

    await signIn(page, people.ed);
    const channels = page.getByRole("navigation");
    await expect(channels).toBeVisible();
    expect((await channels.boundingBox())?.width).toBeGreaterThan(PHONE.width * 0.9);

    await sidebarChannel(page, room.name).click();
    await expect(message(page, text)).toBeVisible();
    await expect(channels).toBeHidden();
    const box = await message(page, text).boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= PHONE.width).toBeTruthy();

    await message(page, text).click();
    await message(page, text).getByTitle("Reply in thread").click();
    const thread = page.getByRole("complementary", { name: "Thread" });
    await expect(thread).toBeVisible();
    expect(await thread.boundingBox()).toMatchObject({ x: 0, width: PHONE.width });
    await thread.getByLabel("Close thread").click();
    await expect(thread).toBeHidden();

    await page.getByLabel("Back to channels").click();
    await expect(channels).toBeVisible();
  });

  test("settings open full width, with a way back to the channels", async ({ page, people, signIn }) => {
    await signIn(page, people.fay);
    await page.getByTitle("Settings").click();
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
    await expect(page.getByRole("navigation")).toBeHidden();

    await page.getByLabel("Back to channels").click();
    await expect(page.getByRole("navigation")).toBeVisible();
  });
});
