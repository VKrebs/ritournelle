import { defineConfig } from "@playwright/test";

const url = "http://localhost:4179";

export default defineConfig({
  testDir: "e2e",
  use: {
    baseURL: url,
    // An installed browser, where Playwright's own cannot be downloaded.
    launchOptions: { executablePath: process.env.CHROME_PATH },
  },
  webServer: {
    // Playwright kills the server, so Vite's lock stays behind and can refuse the next run.
    // The strict port already rules out a second server.
    command: "vite preview --port 4179 --strictPort --bypass-lock",
    url,
    // A server left running could serve an older build.
    reuseExistingServer: false,
  },
});
