import {test, expect, sidebarChannel, unique } from "./fixtures";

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
