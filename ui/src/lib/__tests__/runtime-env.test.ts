/// <reference types="node" />
import { describe, it, expect } from "vitest";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { runInNewContext } from "node:vm";

// The images generate env.js at startup with docker/env.sh. A script error
// there leaves the SPA without its OIDC settings, so the real script is run and
// its output evaluated the way a browser would.
const script = resolve(__dirname, "../../../../docker/env.sh");
// Skip only when sh is missing (ENOENT), e.g. Windows without Git Bash.
const shCheck = spawnSync("sh", ["-c", "true"], { stdio: "ignore" });
const hasSh = !(shCheck.error !== undefined && "code" in shCheck.error && shCheck.error.code === "ENOENT");

function generate(env: Record<string, string>): Record<string, string> {
  const target = join(mkdtempSync(join(tmpdir(), "burst-env-")), "env.js");
  execFileSync("sh", [script], { env: { PATH: process.env.PATH ?? "", BURST_ENV_JS: target, ...env } });
  const window: { __BURST_ENV__?: Record<string, string> } = {};
  runInNewContext(readFileSync(target, "utf8"), { window });
  return window.__BURST_ENV__ ?? {};
}

describe.skipIf(!hasSh)("docker/env.sh", () => {
  it("writes valid JavaScript carrying the settings", () => {
    expect(
      generate({ OIDC_AUTHORITY: "https://id.example", OIDC_CLIENT_ID: "burst", LOCAL_ACCOUNTS: "true" }),
    ).toEqual({
      OIDC_AUTHORITY: "https://id.example",
      OIDC_CLIENT_ID: "burst",
      OIDC_REDIRECT_URI: "",
      OIDC_SCOPE: "",
      LOCAL_ACCOUNTS: "true",
      OPEN_REGISTRATION: "false",
    });
  });

  it("defaults to no OIDC and no Burst account sign-in", () => {
    expect(generate({})).toMatchObject({ OIDC_AUTHORITY: "", LOCAL_ACCOUNTS: "false" });
  });

  it("treats empty settings as unset defaults", () => {
    expect(
      generate({
        OIDC_AUTHORITY: "",
        OIDC_CLIENT_ID: "",
        OIDC_REDIRECT_URI: "",
        OIDC_SCOPE: "",
        LOCAL_ACCOUNTS: "",
        OPEN_REGISTRATION: "",
      }),
    ).toEqual({
      OIDC_AUTHORITY: "",
      OIDC_CLIENT_ID: "",
      OIDC_REDIRECT_URI: "",
      OIDC_SCOPE: "",
      LOCAL_ACCOUNTS: "false",
      OPEN_REGISTRATION: "false",
    });
  });

  it("fails rather than serving no configuration when it cannot write", () => {
    const target = "/nonexistent/env.js";
    const result = spawnSync("sh", [script], {
      env: { PATH: process.env.PATH ?? "", BURST_ENV_JS: target },
      encoding: "utf8",
    });
    expect(result.error).toBeUndefined();
    expect(result.signal).toBeNull();
    expect(result.status).toBeGreaterThan(0);
    expect(result.stderr).toContain(target);
  });
});
