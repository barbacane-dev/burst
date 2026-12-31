import {test, expect, channelWith, message, send, sidebarChannel, unique } from "./fixtures";

test.describe("messages", () => {
  test("a message reaches the other member's open channel at once", async ({ page, people, apiAs, windowOf, signIn }) => {
    const room = await channelWith(apiAs, people.dave, [people.bob]);
    await signIn(page, people.dave);
    await page.goto(`/channels/${room.id}`);
    const bob = await windowOf(people.bob);
    await bob.goto(`/channels/${room.id}`);

    const text = unique("hello");
    await send(page, text);
    await expect(message(page, text)).toBeVisible();
    await expect(message(bob, text)).toBeVisible();
    await expect(message(bob, text)).toContainText(people.dave.displayName);
  });

  test("the other member sees who is typing", async ({ page, people, apiAs, windowOf, signIn }) => {
    const room = await channelWith(apiAs, people.ed, [people.fay]);
    await signIn(page, people.ed);
    await page.goto(`/channels/${room.id}`);
    const bob = await windowOf(people.fay);
    await bob.goto(`/channels/${room.id}`);

    await page.getByLabel("Message input").pressSequentially("still typ", { delay: 50 });
    await expect(bob.getByRole("status")).toContainText(`${people.ed.displayName} is typing`);
  });

  test("a member replies in a thread, and the author reads the reply", async ({ page, people, apiAs, windowOf, signIn }) => {
    const room = await channelWith(apiAs, people.gil, [people.hal]);
    const root = unique("question");
    await signIn(page, people.gil);
    await page.goto(`/channels/${room.id}`);
    await send(page, root);

    const bob = await windowOf(people.hal);
    await bob.goto(`/channels/${room.id}`);
    await message(bob, root).hover();
    await message(bob, root).getByTitle("Reply in thread").click();
    const reply = unique("answer");
    const thread = bob.getByRole("complementary", { name: "Thread" });
    await thread.getByPlaceholder("Reply in thread…").fill(reply);
    await thread.getByPlaceholder("Reply in thread…").press("Enter");
    await expect(thread.getByRole("listitem").getByText(reply)).toBeVisible();

    await message(page, root).hover();
    await message(page, root).getByTitle("Reply in thread").click();
    await expect(page.getByRole("complementary", { name: "Thread" }).getByRole("listitem").getByText(reply)).toBeVisible();
  });

  test("the members and pinned panels take the place of an open thread", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.hal, [people.gil]);
    const root = unique("side panels");
    await (await apiAs(people.hal)).post(`/channels/${room.id}/messages`, { content: root });
    await signIn(page, people.hal);
    await page.goto(`/channels/${room.id}`);
    const thread = page.getByRole("complementary", { name: "Thread" });
    const members = page.getByRole("complementary", { name: "Channel members" });
    const pins = page.getByRole("complementary", { name: "Pinned messages" });

    await message(page, root).hover();
    await message(page, root).getByTitle("Reply in thread").click();
    await expect(thread).toBeVisible();

    await page.getByLabel("Toggle members").click();
    await expect(members).toBeVisible();
    await expect(thread).toBeHidden();

    await page.getByLabel("Toggle pinned messages").click();
    await expect(pins).toBeVisible();
    await expect(members).toBeHidden();

    await message(page, root).hover();
    await message(page, root).getByTitle("Reply in thread").click();
    await expect(thread).toBeVisible();
    await expect(pins).toBeHidden();
  });

  test("a member reacts to a message and takes the reaction back", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.dave, [people.fay]);
    const text = unique("react to me");
    await (await apiAs(people.dave)).post(`/channels/${room.id}/messages`, { content: text });

    await signIn(page, people.fay);
    await page.goto(`/channels/${room.id}`);
    await message(page, text).hover();
    await message(page, text).getByTitle("Add reaction").click();
    await page.getByRole("button", { name: "👍", exact: true }).first().click();
    const pill = message(page, text).getByRole("button", { name: /👍\s*1/ });
    await expect(pill).toBeVisible();
    await pill.click();
    await expect(message(page, text).getByRole("button", { name: /👍\s*1/ })).toHaveCount(0);
  });

  test("a member pins a message, finds it in the pins, and unpins it", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.ed, [people.hal]);
    const text = unique("pin me");
    await (await apiAs(people.ed)).post(`/channels/${room.id}/messages`, { content: text });

    await signIn(page, people.hal);
    await page.goto(`/channels/${room.id}`);
    await message(page, text).hover();
    await message(page, text).getByTitle("Pin message").click();
    await page.getByLabel("Toggle pinned messages").click();
    const pins = page.getByRole("complementary", { name: "Pinned messages" });
    await expect(pins.getByText(text)).toBeVisible();
    await pins.getByRole("button", { name: "Unpin" }).click();
    await expect(pins.getByText(text)).toHaveCount(0);
  });

  test("a mention is completed from the list and shown as a mention", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.gil, [people.bob]);
    await signIn(page, people.gil);
    await page.goto(`/channels/${room.id}`);
    const composer = page.getByLabel("Message input");
    await composer.pressSequentially(`ping @${people.bob.username.slice(0, -1)}`);
    const suggestions = page.getByRole("listbox", { name: "Mention suggestions" });
    await suggestions.getByRole("option", { name: new RegExp(people.bob.displayName) }).click();
    await expect(composer).toHaveValue(new RegExp(`@${people.bob.username}`));
    await page.getByLabel("Send message").click();
    await expect(message(page, "ping").getByText(`@${people.bob.username}`)).toBeVisible();
  });

  test("a member sends a file, which the other member opens", async ({ page, people, apiAs, windowOf, signIn }) => {
    const room = await channelWith(apiAs, people.dave, [people.hal]);
    await signIn(page, people.dave);
    await page.goto(`/channels/${room.id}`);
    const name = `${unique("notes")}.txt`;
    await page.locator('input[type="file"]').setInputFiles({ name, mimeType: "text/plain", buffer: Buffer.from("meeting notes\n") });
    await page.getByLabel("Message input").fill("the notes");
    await page.getByLabel("Send message").click();
    await expect(message(page, "the notes").getByText(name)).toBeVisible();

    const bob = await windowOf(people.hal);
    await bob.goto(`/channels/${room.id}`);
    const link = message(bob, "the notes").getByRole("link", { name: new RegExp(name) });
    const href = await link.getAttribute("href");
    const download = await bob.request.get(href!);
    expect(download.status()).toBe(200);
    expect(await download.text()).toBe("meeting notes\n");
  });

  test("a member edits their message, and the other sees the edit at once", async ({ page, people, apiAs, signIn, windowOf }) => {
    const room = await channelWith(apiAs, people.ed, [people.gil]);
    await signIn(page, people.ed, `/channels/${room.id}`);
    const bob = await windowOf(people.gil, `/channels/${room.id}`);
    const text = unique("lunch at noon");
    await send(page, text);

    await message(page, text).hover();
    await message(page, text).getByTitle("Edit message").click();
    const edited = text.replace("noon", "one");
    await page.getByLabel("Edit message").fill(edited);
    await page.getByLabel("Edit message").press("Enter");
    await expect(message(page, edited).getByText("(edited)")).toBeVisible();
    await expect(message(bob, edited).getByText("(edited)")).toBeVisible();
  });

  test("a member deletes their message, and a moderator deletes another's", async ({ page, people, apiAs, signIn, windowOf }) => {
    const room = await channelWith(apiAs, people.hal, [people.fay]);
    const mine = unique("oops");
    const theirs = unique("off topic");
    await (await apiAs(people.fay)).post(`/channels/${room.id}/messages`, { content: mine });
    await (await apiAs(people.fay)).post(`/channels/${room.id}/messages`, { content: theirs });

    const bob = await windowOf(people.fay, `/channels/${room.id}`);
    await message(bob, mine).hover();
    await message(bob, mine).getByTitle("Delete message").click();
    await message(bob, mine).getByRole("button", { name: "Delete", exact: true }).click();
    await expect(message(bob, mine)).toHaveCount(0);

    // The channel's owner moderates it.
    await signIn(page, people.hal, `/channels/${room.id}`);
    await message(page, theirs).hover();
    await expect(message(page, theirs).getByTitle("Edit message")).toHaveCount(0);
    await message(page, theirs).getByTitle("Delete message").click();
    await message(page, theirs).getByRole("button", { name: "Delete", exact: true }).click();
    await expect(message(page, theirs)).toHaveCount(0);
    await expect(message(bob, theirs)).toHaveCount(0);
    await expect(page.getByText("This message was deleted").first()).toBeVisible();
  });

  test("markdown renders as formatting", async ({ page, people, apiAs, signIn }) => {
    const room = await channelWith(apiAs, people.gil, []);
    await signIn(page, people.gil);
    await page.goto(`/channels/${room.id}`);
    const tag = unique("md");
    await send(page, `${tag} **bold** and \`code\``);
    await expect(message(page, tag).locator("strong", { hasText: "bold" })).toBeVisible();
    await expect(message(page, tag).locator("code", { hasText: "code" })).toBeVisible();
  });

  test("a message in another channel shows as unread in the sidebar", async ({ page, people, apiAs, signIn }) => {
    const busy = await channelWith(apiAs, people.ed, [people.carol], "busy");
    const quiet = await channelWith(apiAs, people.ed, [people.carol], "quiet");
    await signIn(page, people.carol);
    await page.goto(`/channels/${quiet.id}`);

    await (await apiAs(people.ed)).post(`/channels/${busy.id}/messages`, { content: unique("news") });
    const unread = page.getByRole("navigation").getByRole("button", { name: `${busy.name} 1`, exact: true });
    await expect(unread).toBeVisible();
    await sidebarChannel(page, busy.name).click();
    await expect(unread).toHaveCount(0);
  });
});
