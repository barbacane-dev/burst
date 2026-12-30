import { fileURLToPath } from "node:url";
import { test, expect, message, unique } from "./fixtures";

test.describe("integrations and custom emoji", () => {
  test("an incoming webhook made in the admin panel posts into its channel", async ({ page, people, apiAs, signIn }) => {
    const name = unique("hooks");
    const channel = (await (await apiAs(people.alice)).post("/channels", { name, kind: "public" })) as { id: string };

    await signIn(page, people.alice, "/admin");
    await page.getByRole("button", { name: "Webhooks", exact: true }).click();
    await page.getByRole("button", { name: "Create Webhook" }).click();
    await page.locator("select").filter({ hasText: "Select channel..." }).selectOption({ label: name });
    const hookName = unique("ci");
    await page.getByLabel("Name").fill(hookName);
    await page.getByRole("button", { name: "Create", exact: true }).click();
    const token = (await page.locator("code").first().textContent())!.trim();
    const trigger = page.getByText(/Trigger: POST \/api\/webhooks\/wh_[^/]+\/trigger/).first();
    const triggerPath = (await trigger.textContent())!.replace("Trigger: POST ", "").trim();

    const text = unique("build passed");
    const posted = await page.request.post(triggerPath, {
      headers: { Authorization: `Bearer ${token}` },
      data: { content: text },
    });
    expect(posted.ok(), `${posted.status()} ${await posted.text()}`).toBeTruthy();

    await page.goto(`/channels/${channel.id}`);
    await expect(message(page, text)).toBeVisible();
  });

  test("a custom emoji an admin uploads is offered as a reaction", async ({ page, people, apiAs, signIn }) => {
    const shortcode = unique("parrot").replace(/-/g, "_");
    await signIn(page, people.alice, "/admin");
    await page.getByRole("button", { name: "Emojis", exact: true }).click();
    await page.getByLabel("Shortcode").fill(shortcode);
    await page
      .locator('input[type="file"]')
      .setInputFiles(fileURLToPath(new URL("../../tests/http/fixtures/Digital_punk_pirate_avatar_small.png", import.meta.url)));
    await page.getByRole("button", { name: "Upload" }).click();
    await expect(page.getByText(`:${shortcode}:`).first()).toBeVisible();

    const name = unique("emoji");
    const channel = (await (await apiAs(people.alice)).post("/channels", { name, kind: "public" })) as { id: string };
    const text = unique("react with the parrot");
    await (await apiAs(people.alice)).post(`/channels/${channel.id}/messages`, { content: text });
    await page.goto(`/channels/${channel.id}`);
    await message(page, text).hover();
    await message(page, text).getByTitle("Add reaction").click();
    await page.getByTitle(`:${shortcode}:`).click();
    await expect(message(page, text).getByRole("img", { name: shortcode })).toBeVisible();
  });

  test("a guest sees neither browsing nor creating channels", async ({ page, people, apiAs }) => {
    const username = unique("gus");
    const guest = { username, displayName: `Gus ${username}`, password: "a guest's passphrase" };
    await (await apiAs(people.alice)).post("/admin/users", { ...guest, role: "guest" });
    await page.goto("/login");
    await page.locator("#username").fill(guest.username);
    await page.locator("#password").fill(guest.password);
    await page.getByRole("button", { name: /^Sign in/ }).click();
    await expect(page.getByRole("navigation").getByRole("heading", { name: "Channels" })).toBeVisible();
    await expect(page.getByTitle("Browse channels")).toHaveCount(0);
    await expect(page.getByTitle("Create channel")).toHaveCount(0);
    await expect(page.getByTitle("New direct message")).toHaveCount(0);
  });
});
