import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { defineConfig } from "@playwright/test";

// A new folder for each run, for what the tests share: the household that `founding.setup.ts`
// makes. Test workers load this file again, with the environment of the run, so they neither make
// a folder of their own nor remove this one.
if (!process.env.RITOURNELLE_E2E) {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-e2e-"));
  process.env.RITOURNELLE_E2E = folder;
  process.on("exit", () => {
    try {
      rmSync(folder, { recursive: true, force: true });
    } catch {
      // Windows may still hold a file. They are in the temporary folder.
    }
  });
}

export default defineConfig({
  testDir: "e2e",
  // Each test has its own browser context, and those that change something have a server of their
  // own. None changes anything on the servers that are shared, so all can run side by side.
  fullyParallel: true,
  // The processors of the machine that checks on GitHub. More was no faster on a smaller one.
  workers: 4,
  // A forgotten `test.only` would skip the other tests and still pass.
  forbidOnly: !!process.env.CI,
  use: {
    // A test that looks for words sets its own; this keeps the others from following the machine.
    locale: "en-US",
    // The tests are about the server. `offline.spec.ts` allows the worker.
    serviceWorkers: "block",
    // An installed browser, where Playwright's own cannot be downloaded.
    launchOptions: { executablePath: process.env.CHROME_PATH },
  },
  projects: [
    // Founds a household once, which every server of the tests copies.
    { name: "founding", testMatch: "founding.setup.ts" },
    { name: "app", testIgnore: "founding.setup.ts", dependencies: ["founding"] },
  ],
});
