/// <reference types="vitest/config" />
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/**
 * Serves `sw/sw.js` as `/sw.js` with the build's id written in: a hash of the
 * bundle's file names, which carry content hashes, so every change to the
 * client changes the worker and the browser installs it as an update.
 */
function serviceWorker(): Plugin {
  const source = (build: string) =>
    readFileSync(new URL("./sw/sw.js", import.meta.url), "utf8").replace("__BUILD_ID__", build);
  return {
    name: "burst-service-worker",
    configureServer(server) {
      server.middlewares.use("/sw.js", (_req, res) => {
        res.setHeader("Content-Type", "text/javascript; charset=utf-8");
        res.setHeader("Cache-Control", "no-cache");
        res.end(source("dev"));
      });
    },
    generateBundle(_options, bundle) {
      const hash = createHash("sha256");
      for (const name of Object.keys(bundle).sort()) hash.update(`${name}\n`);
      this.emitFile({
        type: "asset",
        fileName: "sw.js",
        source: source(hash.digest("hex").slice(0, 16)),
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), serviceWorker()],
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: "./src/test/setup.ts",
    exclude: ["e2e/**", "node_modules/**"],
  },
  server: {
    proxy: {
      "/api": {
        target: "http://localhost:8080",
      },
      "/ws": {
        target: "http://localhost:8080",
        ws: true,
      },
      "/oauth": {
        target: "http://localhost:9099",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/oauth/, ""),
      },
    },
  },
});
