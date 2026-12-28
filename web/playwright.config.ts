import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { defineConfig } from "@playwright/test";

const url = "http://localhost:4179";
const program = join(
  import.meta.dirname,
  "..",
  "target",
  "release",
  process.platform === "win32" ? "ritournelle.exe" : "ritournelle",
);

// A new data folder for each run. Test workers load this file again, with the environment of the
// run, so they neither make a folder of their own nor remove this one.
if (!process.env.RITOURNELLE_E2E_DATA) {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-e2e-"));
  process.env.RITOURNELLE_E2E_DATA = folder;
  process.on("exit", () => {
    try {
      rmSync(folder, { recursive: true, force: true });
    } catch {
      // Windows may still hold the files of the killed server. They are in the temporary folder.
    }
  });
}

export default defineConfig({
  testDir: "e2e",
  // Each test has its own browser context, and those that change files have a server of their
  // own. None changes anything on the one server, so all can run side by side.
  fullyParallel: true,
  // The processors of the machine that checks on GitHub. More was no faster on a smaller one.
  workers: 4,
  // A forgotten `test.only` would skip the other tests and still pass.
  forbidOnly: !!process.env.CI,
  use: {
    baseURL: url,
    // A test that looks for words sets its own; this keeps the others from following the machine.
    locale: "en-US",
    // The tests are about the server. `offline.spec.ts` allows the worker.
    serviceWorkers: "block",
    // An installed browser, where Playwright's own cannot be downloaded.
    launchOptions: { executablePath: process.env.CHROME_PATH },
  },
  webServer: {
    // The program that `cargo xtask build` made, with the page inside it.
    command: `"${program}" serve`,
    env: {
      RITOURNELLE_DATA: process.env.RITOURNELLE_E2E_DATA,
      // The server takes an address, not a name.
      RITOURNELLE_LISTEN: `127.0.0.1:${new URL(url).port}`,
      // `pages.spec.ts` looks for it, which shows that the page asks the server.
      RITOURNELLE_SOURCE: "https://code.example.org/ritournelle",
    },
    url: `${url}/api/health`,
    // A server left running could serve an older build.
    reuseExistingServer: false,
  },
});
