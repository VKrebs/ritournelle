// Installing, opening without waiting for the network, and moving to a newer build.
import { test as base, chromium, expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { serveCopy, textOfBuild } from "./builds.ts";

const test = base.extend<{ build: Awaited<ReturnType<typeof serveCopy>> }>({
  build: async ({ browserName: _ }, use) => {
    const build = await serveCopy();
    await use(build);
    await build.remove();
  },
});

test.use({ serviceWorkers: "allow", locale: "en-US" });

const nowText = textOfBuild(1);
const nextText = textOfBuild(2);
const heading = (page: Page) => page.getByRole("heading", { level: 1 });

/** Where the service worker of this page is. */
function worker(page: Page) {
  return page.evaluate(async () => {
    const registration = await navigator.serviceWorker.getRegistration();
    return {
      active: registration?.active?.state,
      installing: Boolean(registration?.installing),
      waiting: Boolean(registration?.waiting),
      controls: Boolean(navigator.serviceWorker.controller),
      caches: await caches.keys(),
    };
  });
}

/** Opens the app for the first time, and waits until it is kept on the device. */
async function visit(page: Page, url: string) {
  await page.goto(url);
  await expect.poll(async () => (await worker(page)).active).toBe("activated");
}

/** A first visit, then an opening that the worker answers. */
async function visitTwice(page: Page, url: string) {
  await visit(page, url);
  await page.reload();
  await expect(heading(page)).toBeVisible();
  expect((await worker(page)).controls).toBe(true);
}

/** Counts how often the tab loads a page, in the tab itself, so that nothing is missed. */
async function countLoads(page: Page) {
  await page.addInitScript(() => {
    sessionStorage.setItem("loads", String(Number(sessionStorage.getItem("loads")) + 1));
  });
  return () => page.evaluate(() => Number(sessionStorage.getItem("loads")));
}

const newBuildWaits = (page: Page) =>
  expect.poll(async () => (await worker(page)).waiting).toBe(true);

test("a browser accepts to install the app", async ({ baseURL }) => {
  // A browser that forgets everything, as in the other tests, installs nothing.
  const context = await chromium.launchPersistentContext("", {
    executablePath: process.env.CHROME_PATH,
    baseURL,
    serviceWorkers: "allow",
  });
  try {
    const page = await context.newPage();
    await visit(page, "/");
    const session = await context.newCDPSession(page);
    const { installabilityErrors } = await session.send("Page.getInstallabilityErrors");
    expect(installabilityErrors).toEqual([]);
    const { url, errors } = await session.send("Page.getAppManifest");
    expect(url).toBe(`${baseURL}/app.webmanifest`);
    expect(errors).toEqual([]);
  } finally {
    await context.close();
  }
});

test("the manifest and the page name the app and its icons", async ({ page, request }) => {
  const manifest = await (await request.get("/app.webmanifest")).json();
  expect(manifest).toMatchObject({
    name: "Ritournelle",
    short_name: "Ritournelle",
    id: "/",
    start_url: "/",
    scope: "/",
    display: "standalone",
    theme_color: "#222a28",
    background_color: "#222a28",
  });
  expect(
    manifest.icons.map((icon: { sizes: string; purpose?: string }) => [icon.sizes, icon.purpose]),
  ).toEqual([
    ["192x192", undefined],
    ["512x512", undefined],
    ["512x512", "maskable"],
  ]);

  await page.goto("/");
  const apple = page.locator('link[rel="apple-touch-icon"]');
  await expect(apple).toHaveAttribute("href", "/icons/apple-180.png");
  const tab = await page.locator('link[rel="icon"]').getAttribute("href");
  expect((await request.get(tab ?? "")).headers()["content-type"]).toContain("image/svg+xml");

  const icons = [...manifest.icons, { src: "/icons/apple-180.png", sizes: "180x180" }];
  for (const { src, sizes } of icons) {
    const found = await page.evaluate(async (src) => {
      const image = new Image();
      image.src = src;
      await image.decode();
      const canvas = new OffscreenCanvas(image.naturalWidth, image.naturalHeight);
      const context = canvas.getContext("2d");
      context?.drawImage(image, 0, 0);
      // The corner, the ribbon at the right edge, and the bowl of the letter.
      const at = (x: number, y: number) => [
        ...(context?.getImageData(x * (canvas.width - 1), y * (canvas.height - 1), 1, 1).data ??
          []),
      ];
      return {
        sizes: `${image.naturalWidth}x${image.naturalHeight}`,
        corner: at(0, 0),
        ribbon: at(1, 0.7),
        letter: at(0.66, 0.34),
      };
    }, src);
    expect(found, src).toEqual({
      sizes,
      corner: [34, 42, 40, 255],
      ribbon: [242, 223, 139, 255],
      letter: [238, 240, 234, 255],
    });
  }
});

test("once visited, the app opens within 2 seconds on a slow phone and network", async ({
  page,
  context,
  build,
}) => {
  await visit(page, build.url);
  build.slowDown(5000);
  const session = await context.newCDPSession(page);
  await session.send("Emulation.setCPUThrottlingRate", { rate: 4 });
  // Time since the start of the navigation, taken by the page when the heading appears.
  await page.addInitScript(() => {
    new MutationObserver((_, observer) => {
      if (document.querySelector("h1")?.checkVisibility()) {
        document.documentElement.dataset.openedAfter = String(performance.now());
        observer.disconnect();
      }
    }).observe(document, { childList: true, subtree: true });
  });
  await page.goto(build.url, { timeout: 30_000 });
  await expect(heading(page)).toHaveText("Today", { timeout: 30_000 });
  const openedAfter = Number(await page.locator("html").getAttribute("data-opened-after"));
  test.info().annotations.push({ type: "opened after", description: `${openedAfter} ms` });
  console.log(`Opened after ${Math.round(openedAfter)} ms.`);
  expect(openedAfter).toBeLessThan(2000);
});

test("the app opens when the server cannot be reached", async ({ page, build }) => {
  await visit(page, build.url);
  await build.stop();
  const failed: string[] = [];
  page.on("requestfailed", (request) => failed.push(request.url()));
  for (const { path } of [...screenList, { path: "/?x=1" }, { path: "/nowhere" }]) {
    await page.goto(build.url + path);
    await expect(heading(page)).toBeVisible();
  }
  await page.goto(`${build.url}/household`);
  await expect(page.getByTestId("core-version")).toHaveText(/^\d/);
  await page.evaluate(() => document.fonts.ready);
  expect(failed).toEqual([]);
  // A file of the app is itself, also when opened in a tab.
  const image = await page.goto(`${build.url}/icons/icon-192.png`);
  expect(image?.headers()["content-type"]).toBe("image/png");
});

test.describe("in French", () => {
  test.use({ locale: "fr-FR" });

  test("the language is on the device from the first visit", async ({ page, build }) => {
    await visit(page, build.url);
    await build.stop();
    await page.reload();
    await expect(heading(page)).toHaveText("Aujourd’hui");
  });
});

test("the first visit ever does not reload", async ({ page, build }) => {
  const loads = await countLoads(page);
  await visit(page, build.url);
  expect(await worker(page)).toMatchObject({ waiting: false, controls: false });
  expect(await loads()).toBe(1);
});

test("a new build is used at the next opening", async ({ page, context, build }) => {
  const loads = await countLoads(page);
  const failed: string[] = [];
  context.on("requestfailed", (request) => {
    // The reload gives up what the page was still loading.
    if (request.failure()?.errorText !== "net::ERR_ABORTED") {
      failed.push(request.url());
    }
  });
  await visitTwice(page, build.url);
  await page.evaluate(() => caches.open("another-app"));
  const [earlier] = (await worker(page)).caches.filter((name) => name !== "another-app");
  build.upgrade();

  // The first opening after the upgrade shows the earlier build, and fetches the new one.
  await page.reload();
  await expect(page.getByText(nowText)).toBeVisible();
  await newBuildWaits(page);
  await expect(page.getByText(nowText)).toBeVisible();
  const before = await loads();

  // The second uses it, after loading once more by itself.
  await page.reload();
  await expect(page.getByText(nextText)).toBeVisible();
  await expect.poll(async () => (await worker(page)).caches.length).toBe(2);
  const after = await worker(page);
  expect(after).toMatchObject({ waiting: false, installing: false, active: "activated" });
  // Only the cache of this build is left, and those of others are not touched.
  expect(after.caches).toContain("another-app");
  expect(after.caches).not.toContain(earlier);
  // Nothing waits, so nothing can load the page again.
  expect(await loads()).toBe(before + 2);
  expect(failed).toEqual([]);
  expect(build.requests.filter(({ status }) => status >= 400)).toEqual([]);
});

// Chrome can leave a new worker waiting for good when it is asked too early. That does not happen
// every time, so several builds are tried.
test("every new build takes over at the next opening", async ({ page, build }) => {
  test.slow();
  await visitTwice(page, build.url);
  for (const generation of [2, 3, 4, 5, 6, 7, 8]) {
    build.upgrade();
    await page.reload();
    await newBuildWaits(page);
    await page.reload();
    await expect(page.getByText(textOfBuild(generation))).toBeVisible();
  }
});

test("another open tab keeps working on the earlier build", async ({ page, context, build }) => {
  await visitTwice(page, build.url);
  const other = await context.newPage();
  const loads = await countLoads(other);
  await other.goto(build.url);
  await expect(other.getByText(nowText)).toBeVisible();
  build.upgrade();
  await page.reload();
  await newBuildWaits(page);
  await page.reload();
  await expect(page.getByText(nextText)).toBeVisible();

  await expect(other.getByText(nowText)).toBeVisible();
  // The browser may empty its ordinary cache at any time, and the earlier files are gone.
  const session = await context.newCDPSession(other);
  await session.send("Network.clearBrowserCache");
  await other.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await expect(other.getByTestId("core-version")).toHaveText(/^\d/);
  expect(await loads()).toBe(1);
});

test("a build does not reload what someone has started to use", async ({
  page,
  context,
  build,
}) => {
  await visitTwice(page, build.url);
  const loads = await countLoads(page);
  // While the earlier worker still answers another tab, the new one cannot take over.
  const release = build.hold("/held");
  const other = await context.newPage();
  await other.goto(build.url);
  const held = other.evaluate(() => fetch("/held").then((response) => response.status));
  build.upgrade();
  await page.reload();
  await newBuildWaits(page);
  await page.addInitScript(() => {
    const post = ServiceWorker.prototype.postMessage;
    ServiceWorker.prototype.postMessage = function (...message) {
      document.documentElement.dataset.asked = "";
      (post as (...args: unknown[]) => void).apply(this, message);
    };
  });
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-asked", "");
  await page.keyboard.press("Tab");
  const before = await loads();
  release();
  await held;
  await expect.poll(async () => (await worker(page)).waiting).toBe(false);
  await expect.poll(async () => (await worker(page)).active).toBe("activated");
  await expect(page.getByText(nowText)).toBeVisible();
  expect(await loads()).toBe(before);
});

for (const [how, path] of [
  ["missing", "/assets/rules-build2.wasm"],
  // The server was upgraded again while the files were on their way.
  ["different", "/index.html"],
] as const) {
  test(`a build with a ${how} file is not used`, async ({ page, build }) => {
    await visitTwice(page, build.url);
    const [earlier] = (await worker(page)).caches;
    build.upgrade();
    build.spoil(path, how);
    await page.reload();
    await expect.poll(() => build.requests.some((request) => request.path === path)).toBe(true);
    await expect.poll(async () => (await worker(page)).caches).toEqual([earlier]);
    await expect
      .poll(() => worker(page))
      .toMatchObject({ installing: false, waiting: false, active: "activated" });
    await page.reload();
    await expect(page.getByText(nowText)).toBeVisible();

    // The next try succeeds.
    build.mend();
    await page.reload();
    await newBuildWaits(page);
    await page.reload();
    await expect(page.getByText(nextText)).toBeVisible();
  });
}

test("a typeface for another alphabet is kept when first used", async ({ page, build }) => {
  await visitTwice(page, build.url);
  const asked = () => build.requests.filter(({ path }) => path.includes("inter-latin-ext")).length;
  const use = () =>
    page.evaluate(async () => (await document.fonts.load('18px "Inter Variable"', "ł")).length);
  expect(asked()).toBe(0);
  expect(await use()).toBeGreaterThan(0);
  expect(asked()).toBe(1);
  await build.stop();
  await page.reload();
  expect(await use()).toBeGreaterThan(0);
});

test("answers of the server's own interface are never kept", async ({ page, build }) => {
  await visitTwice(page, build.url);
  const asked = () => build.requests.filter(({ path }) => path === "/api/health").length;
  const ask = () => page.evaluate(() => fetch("/api/health").then((response) => response.text()));
  await ask();
  await ask();
  expect(asked()).toBe(2);
  // Opened in a tab, it is the server's answer and not the page.
  await page.goto(`${build.url}/api/health`);
  await expect(page.locator("body")).toHaveText('{"status":"ok"}');
  expect(asked()).toBe(3);
  await page.goto(build.url);
  await build.stop();
  await expect(ask()).rejects.toThrow("Failed to fetch");
});

test("the app works when the browser refuses a service worker", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") {
      errors.push(message.text());
    }
  });
  await page.addInitScript(() => {
    ServiceWorkerContainer.prototype.register = () => {
      document.documentElement.dataset.refused = "";
      return Promise.reject(new DOMException("Refused.", "SecurityError"));
    };
  });
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("data-refused", "");
  await expect(heading(page)).toHaveText("Today");
  expect(errors).toEqual([]);
});
