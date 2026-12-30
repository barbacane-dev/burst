import { defineConfig, devices } from "@playwright/test";

/**
 * Browser tests of the basic flows, against a running Burst install: the
 * web client and the API through the gateway, as people use it.
 *
 * E2E_BASE_URL     the install's address (default http://localhost:8080)
 * E2E_ADMIN_USERNAME, E2E_ADMIN_PASSWORD
 *                  an admin's Burst account, such as the first admin
 * E2E_BROWSER_CHANNEL
 *                  an installed browser to use, such as chrome, instead of
 *                  Playwright's own Chromium
 *
 * Each run creates its own users, so a run can repeat on the same install.
 * See e2e/README.md.
 */
export default defineConfig({
  testDir: "./e2e",
  globalSetup: "./e2e/global-setup.ts",
  // The flows share users and channels created per run; one at a time keeps
  // them independent of the order a worker picks.
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  timeout: 30_000,
  expect: { timeout: 7_000 },

  use: {
    baseURL: process.env.E2E_BASE_URL ?? "http://localhost:8080",
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },

  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"], channel: process.env.E2E_BROWSER_CHANNEL },
    },
  ],
});
