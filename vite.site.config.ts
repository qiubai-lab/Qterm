import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

import { pages, siteConfig, siteSeo } from "./scripts/site/seo.mjs";

const site = siteConfig();
const source = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  root: source("./site"),
  publicDir: source("./site/public"),
  base: site.base,
  plugins: [
    react(),
    siteSeo(site),
    {
      name: "browser-only",
      enforce: "pre",
      resolveId(id) {
        if (id.startsWith("@tauri-apps/") || /(?:^|\/)(?:lib\/tauri|remoteRuntime)(?:\/|$)/.test(id)) {
          this.error(`Native desktop import in browser code: ${id}`);
        }
      },
    },
  ],
  resolve: {
    alias: [
      { find: "@qterm/services", replacement: source("./src/demo/services") },
      { find: "/src", replacement: source("./src") },
    ],
  },
  build: {
    outDir: source("./dist-site"),
    emptyOutDir: true,
    rollupOptions: {
      input: Object.fromEntries(pages.map(page => [page.path || "index", source(`./site/${page.path}index.html`)])),
      output: { manualChunks: { terminal: ["@xterm/xterm", "@xterm/addon-fit"] } },
    },
  },
  server: { port: 1422, strictPort: true },
  test: { root: source("./"), environment: "jsdom", setupFiles: source("./src/test/setup.ts"), include: ["src/**/*.test.{ts,tsx}"] },
});
