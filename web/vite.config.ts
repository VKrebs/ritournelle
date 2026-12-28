import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";
import { keptFiles } from "./scripts/kept-files.ts";
import { screenList } from "./src/screen-list.ts";

/** Puts into the built service worker the files that it keeps and the addresses of the app. */
function offlineList(): Plugin {
  let folder = "";
  return {
    name: "offline-list",
    apply: "build",
    configResolved(config) {
      folder = resolve(config.root, config.build.outDir);
    },
    // Once every file is written, so that the list says what the server will send.
    writeBundle() {
      const worker = join(folder, "service-worker.js");
      const parts = readFileSync(worker, "utf8").split("BUILD");
      if (parts.length !== 2) {
        throw new Error("The service worker must name BUILD exactly once.");
      }
      const addresses = screenList.map((screen) => screen.path);
      writeFileSync(worker, parts.join(JSON.stringify({ ...keptFiles(folder), addresses })));
    },
  };
}

export default defineConfig({
  plugins: [react(), offlineList()],
  build: {
    // The server will refuse inline scripts and `data:` files, so every file stays a file.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rolldownOptions: {
      input: { index: "index.html", "service-worker": "src/service-worker.ts" },
      output: {
        // A browser finds a newer worker at the address of the one it has.
        entryFileNames: ({ name }) =>
          name === "service-worker" ? "[name].js" : "assets/[name]-[hash].js",
      },
    },
  },
});
