import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  define: { __QTERM_DEMO__: false, __QTERM_SERVER__: true },
  resolve: { alias: [{ find: "@qterm/services", replacement: fileURLToPath(new URL("./src/server/services", import.meta.url)) }, { find: "/src", replacement: fileURLToPath(new URL("./src", import.meta.url)) }] },
  test: { root: fileURLToPath(new URL("./", import.meta.url)), environment: "jsdom", setupFiles: ["./src/test/setup.ts"], include: ["src/server/**/*.test.{ts,tsx}"] },
});
