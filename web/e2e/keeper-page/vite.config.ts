// Builds the test page of the keeper, with the settings that matter for it in `../../vite.config.ts`.
import { join } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  root: import.meta.dirname,
  // Beside the real app, which the test server has at `/`.
  base: "/keeper-page/",
  worker: { format: "es" },
  build: {
    outDir: join(import.meta.dirname, "..", "..", "..", "target", "keeper-page"),
    emptyOutDir: true,
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
});
