import { expect, test } from "./fixtures";

test.describe("content security policy", () => {
  // A context of its own: the watched page fails on any blocked script, and
  // this test sets one off on purpose.
  test("markup put into the page runs no script", async ({ browser, people, signIn }) => {
    const context = await browser.newContext();
    const page = await context.newPage();
    await signIn(page, people.carol);

    await page.evaluate(() => {
      const box = document.createElement("div");
      box.innerHTML = '<img src="/no-such-picture" onerror="window.injectedRan = true">';
      document.body.append(box);
    });
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => (window as unknown as { injectedRan?: boolean }).injectedRan)).toBeUndefined();
    await context.close();
  });
});
