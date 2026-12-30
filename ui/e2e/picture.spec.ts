import { fileURLToPath } from "node:url";
import { test, expect, channelWith, message, newcomer, unique } from "./fixtures";

const PICTURE = fileURLToPath(new URL("../../tests/http/fixtures/Digital_punk_pirate_avatar.png", import.meta.url));

/** Whether the `<img>` loaded: a broken picture has no natural width. */
async function loaded(image: import("@playwright/test").Locator) {
  await expect(image).toBeVisible();
  await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth)).toBeGreaterThan(0);
}

test.describe("profile picture", () => {
  test("a member sets a picture, which others see, and removes it", async ({ page, people, apiAs, signIn, windowOf }) => {
    const erin = await newcomer(apiAs, people.alice);
    const room = await channelWith(apiAs, people.dave, [erin]);
    const text = unique("hello from erin");
    await (await apiAs(erin)).post(`/channels/${room.id}/messages`, { content: text });

    await signIn(page, erin, "/settings");
    // A 2.3 MB picture: the browser squares and shrinks it under the 1 MiB limit.
    await page.getByLabel("Picture file").setInputFiles(PICTURE);
    const mine = page.getByRole("complementary").first().getByRole("img", { name: erin.displayName });
    await loaded(mine);
    await expect(mine).toHaveAttribute("src", /\/api\/users\/usr_[^/]+\/avatar\?v=[0-9a-f]{16}&access_token=/);

    const dave = await windowOf(people.dave, `/channels/${room.id}`);
    await loaded(message(dave, text).getByRole("img", { name: erin.displayName }));

    await page.getByRole("button", { name: "Remove picture" }).click();
    await expect(page.getByRole("button", { name: "Remove picture" })).toHaveCount(0);
    await expect(page.getByRole("complementary").first().getByRole("img", { name: erin.displayName })).toHaveCount(0);
  });
});
