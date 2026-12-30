import { test, expect, channelWith, sidebarChannel, unique } from "./fixtures";

test.describe("channels", () => {
  test("a member creates a channel and lands in it", async ({ page, people, signIn }) => {
    await signIn(page, people.bob);
    const name = unique("create");
    await page.getByTitle("Create channel").click();
    await page.getByLabel("Channel name").fill(name);
    await page.getByRole("button", { name: "Create", exact: true }).click();
    await expect(page).toHaveURL(/\/channels\/ch_/);
    await expect(page.getByRole("heading", { name: new RegExp(name) })).toBeVisible();
    await expect(sidebarChannel(page, name)).toBeVisible();
  });

  test("another member finds the channel in Browse and joins it", async ({ page, people, apiAs, signIn }) => {
    const name = unique("browse");
    await (await apiAs(people.carol)).post("/channels", { name, kind: "public" });

    await signIn(page, people.bob);
    await page.getByTitle("Browse channels").click();
    const row = page.getByRole("dialog", { name: "Browse Channels" }).getByRole("listitem").filter({ hasText: name });
    await row.getByRole("button", { name: "Join" }).click();
    await expect(page).toHaveURL(/\/channels\/ch_/);
    await expect(sidebarChannel(page, name)).toBeVisible();
  });

  test("a member leaves a channel", async ({ page, people, apiAs, signIn }) => {
    const name = unique("leave");
    const channel = (await (await apiAs(people.carol)).post("/channels", { name, kind: "public" })) as { id: string };
    await (await apiAs(people.bob)).post(`/channels/${channel.id}/members`);

    await signIn(page, people.bob);
    await sidebarChannel(page, name).click();
    await page.getByLabel("Toggle members").click();
    await page.getByRole("button", { name: "Leave channel" }).click();
    await expect(sidebarChannel(page, name)).toHaveCount(0);
  });

  test("a member adds someone to a private channel from the members panel", async ({ page, people, apiAs, signIn }) => {
    const name = unique("private");
    const channel = (await (await apiAs(people.alice)).post("/channels", { name, kind: "private" })) as { id: string };

    await signIn(page, people.alice);
    await page.goto(`/channels/${channel.id}`);
    await page.getByLabel("Toggle members").click();
    await page.getByRole("button", { name: "Add people" }).click();
    await page.getByLabel("Find someone to add").fill(people.carol.displayName);
    await page.getByRole("button", { name: `Add ${people.carol.displayName}` }).click();
    await expect(page.getByLabel("Channel members").getByText(people.carol.displayName)).toBeVisible();
  });

  test("a member creates a private channel, which others cannot browse", async ({ page, people, signIn, windowOf }) => {
    await signIn(page, people.bob);
    const name = unique("secret");
    await page.getByTitle("Create channel").click();
    const dialog = page.getByRole("dialog", { name: "Create Channel" });
    await dialog.getByLabel("Channel name").fill(name);
    await dialog.getByRole("checkbox", { name: /Private/ }).check();
    await dialog.getByRole("button", { name: "Create", exact: true }).click();
    await expect(sidebarChannel(page, name)).toBeVisible();
    await expect(sidebarChannel(page, name).getByLabel("Private")).toBeVisible();

    const carol = await windowOf(people.carol);
    await carol.getByTitle("Browse channels").click();
    await expect(carol.getByRole("dialog", { name: "Browse Channels" })).toBeVisible();
    await expect(carol.getByRole("dialog", { name: "Browse Channels" }).getByText(name)).toHaveCount(0);
  });

  test("a member renames a channel and sets its topic, which the others see at once", async ({ page, people, apiAs, signIn, windowOf }) => {
    const name = unique("rename");
    const channel = (await (await apiAs(people.carol)).post("/channels", { name, kind: "public" })) as { id: string };
    await (await apiAs(people.bob)).post(`/channels/${channel.id}/members`);
    const bob = await windowOf(people.bob, `/channels/${channel.id}`);

    await signIn(page, people.carol, `/channels/${channel.id}`);
    await page.getByRole("button", { name: "Channel settings" }).click();
    const settings = page.getByRole("dialog", { name: "Channel settings" });
    const renamed = `${name}-v2`;
    await settings.getByLabel("Name").fill(renamed);
    await settings.getByLabel("Topic").fill("Where plans happen");
    await settings.getByRole("button", { name: "Save" }).click();
    await expect(settings.getByText("Saved")).toBeVisible();
    await settings.getByRole("button", { name: "Close channel settings" }).click();

    await expect(page.getByRole("heading", { name: renamed })).toBeVisible();
    await expect(bob.getByRole("heading", { name: renamed })).toBeVisible();
    await expect(bob.getByText("Where plans happen")).toBeVisible();
    await expect(sidebarChannel(bob, renamed)).toBeVisible();
  });

  test("a member chooses what they hear about in a channel, and it stays", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.carol, [people.bob]);
    await signIn(page, people.bob, `/channels/${room.id}`);
    await page.getByRole("button", { name: "Channel settings" }).click();
    const settings = page.getByRole("dialog", { name: "Channel settings" });
    await expect(settings.getByRole("radio", { name: /All new messages/ })).toBeChecked();
    await settings.getByRole("radio", { name: /Mentions only/ }).check();
    await expect(settings.getByRole("radio", { name: /Mentions only/ })).toBeChecked();

    await page.reload();
    await page.getByRole("button", { name: "Channel settings" }).click();
    await expect(page.getByRole("dialog", { name: "Channel settings" }).getByRole("radio", { name: /Mentions only/ })).toBeChecked();
  });

  test("an admin archives a channel and brings it back", async ({ page, people, apiAs, signIn }) => {
    const name = unique("archive");
    const channel = (await (await apiAs(people.alice)).post("/channels", { name, kind: "public" })) as { id: string };

    await signIn(page, people.alice);
    await page.goto(`/channels/${channel.id}`);
    await page.getByLabel("Toggle members").click();
    await page.getByRole("button", { name: "Archive channel" }).click();
    await expect(page.getByRole("button", { name: "Unarchive channel" })).toBeVisible();
    await page.getByRole("button", { name: "Unarchive channel" }).click();
    await expect(page.getByRole("button", { name: "Archive channel" })).toBeVisible();
  });
});
