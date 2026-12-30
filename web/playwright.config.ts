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

// A new folder for each run, with the data of the server and what the tests share. Test workers
// load this file again, with the environment of the run, so they neither make a folder of their
// own nor remove this one.
if (!process.env.RITOURNELLE_E2E) {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-e2e-"));
  process.env.RITOURNELLE_E2E = folder;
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
  projects: [
    { name: "app", testIgnore: ["founding.setup.ts", "keeper.spec.ts"] },
    // Founds a household once, which the tests about signing in copy.
    { name: "founding", testMatch: "founding.setup.ts" },
    { name: "keeper", testMatch: "keeper.spec.ts", dependencies: ["founding"] },
  ],
  webServer: {
    // The program that `cargo xtask build` made, with the page inside it.
    command: `"${program}" serve`,
    env: {
      RITOURNELLE_DATA: join(process.env.RITOURNELLE_E2E, "server"),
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
