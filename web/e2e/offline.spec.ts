// Installing, opening without waiting for the network, and moving to a newer build.
import { chromium, expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { serveCopy, textOfBuild } from "./builds.ts";
import { signedInAt } from "./households.ts";
import { test as base } from "./signed-in.ts";

const test = base.extend<{ build: Awaited<ReturnType<typeof serveCopy>> }>({
  build: async ({ shared }, use) => {
    const build = await serveCopy(shared);
    await use(build);
    await build.remove();
  },
  // On both servers. They have one cookie, as a browser tells no ports apart.
  storageState: ({ shared, build, signedIn }, use) => {
    if (!signedIn) {
      return use(undefined);
    }
    const [there, here] = [signedInAt(shared), signedInAt(build.url)];
    return use({ ...there, origins: [...there.origins, ...here.origins] });
  },
});

test.use({ serviceWorkers: "allow", locale: "en-US" });

/**
 * `expect.poll`, asking ten times a second to the end. By default the steps grow to a whole
 * second, and the browser's worker is often ready just after a question.
 */
const soon = <T>(actual: () => T | Promise<T>, options: { timeout?: number } = {}) =>
  expect.poll(actual, { intervals: [100], ...options });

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
  await soon(async () => (await worker(page)).active).toBe("activated");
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

const newBuildWaits = (page: Page) => soon(async () => (await worker(page)).waiting).toBe(true);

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
  // The worker's own tries to reach the server are expected to fail, and so are the questions to
  // the server itself: for the household, and for the address of the source.
  page.on("requestfailed", (request) => {
    // The next page gives up what the one before was still loading.
    const givenUp = request.failure()?.errorText === "net::ERR_ABORTED";
    if (!givenUp && request.serviceWorker() === null && !request.url().includes("/api/")) {
      failed.push(request.url());
    }
  });
  for (const { path } of [...screenList, { path: "/?x=1" }, { path: "/nowhere" }]) {
    await page.goto(build.url + path);
    await expect(heading(page)).toBeVisible();
    await expect(page.getByRole("navigation")).toBeVisible();
  }
  await expect(page.getByText("Your household could not be opened.")).toBeVisible();
  await page.goto(`${build.url}/about`);
  await expect(page.getByTestId("core-version")).toHaveText(/^Version \d/);
  await page.evaluate(() => document.fonts.ready);
  expect(failed).toEqual([]);
  // A file of the app is itself, also when opened in a tab.
  const image = await page.goto(`${build.url}/icons/icon-192.png`);
  expect(image?.headers()["content-type"]).toBe("image/png");
});

test.describe("signed out", () => {
  test.use({ signedIn: false });

  test("the app opens when the server cannot be reached, and says so", async ({ page, build }) => {
    await visit(page, build.url);
    await expect(heading(page)).toHaveText("Welcome back");
    await build.stop();
    for (const { path } of screenList) {
      await page.goto(build.url + path);
      const titles: Record<string, string> = {
        "/about": "About",
        "/server-knows": "What this server knows",
      };
      await expect(heading(page)).toHaveText(titles[path] ?? "The app cannot open yet");
    }
    await page.goto(build.url);
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
    await expect(page.locator("form")).toHaveCount(0);
  });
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
  await soon(async () => (await worker(page)).caches.length).toBe(2);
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

test("the new build is asked to take over only once the page has loaded", async ({
  page,
  build,
}) => {
  await visitTwice(page, build.url);
  build.upgrade();
  await page.reload();
  await newBuildWaits(page);
  // An image that the server does not answer yet keeps the page from having loaded.
  const release = build.hold("/held-image");
  await page.addInitScript(() => {
    if (sessionStorage.getItem("asked") !== null) {
      return;
    }
    document.addEventListener("DOMContentLoaded", () => {
      document.body.append(Object.assign(new Image(), { src: "/held-image", alt: "" }));
    });
    const post = ServiceWorker.prototype.postMessage;
    ServiceWorker.prototype.postMessage = function (...message) {
      const [navigation] = performance.getEntriesByType("navigation");
      const { loadEventStart } = navigation as PerformanceNavigationTiming;
      const sinceLoad = loadEventStart === 0 ? -1 : performance.now() - loadEventStart;
      sessionStorage.setItem("asked", String(sinceLoad));
      (post as (...args: unknown[]) => void).apply(this, message);
    };
  });
  await page.reload({ waitUntil: "domcontentloaded" });
  // Well past the wait that follows the loading.
  await soon(() => page.evaluate(() => performance.now())).toBeGreaterThan(1500);
  release();
  await expect(page.getByText(nextText)).toBeVisible({ timeout: 40_000 });
  const sinceLoad = Number(await page.evaluate(() => sessionStorage.getItem("asked")));
  expect(sinceLoad).toBeGreaterThanOrEqual(500);
});

test("the new build is asked to take over only once this page has all of its files", async ({
  page,
  build,
}) => {
  await visitTwice(page, build.url);
  build.upgrade();
  await page.reload();
  await newBuildWaits(page);
  await page.addInitScript(() => {
    if (sessionStorage.getItem("asked") !== null) {
      return;
    }
    // A keeper that takes longer to load than the rest of the page.
    window.Worker = class extends EventTarget {
      onmessage: ((event: { data: unknown }) => void) | null = null;
      constructor() {
        super();
        setTimeout(() => this.onmessage?.({ data: { kind: "loaded" } }), 1500);
      }
      postMessage() {}
      terminate() {}
    } as unknown as typeof Worker;
    const post = ServiceWorker.prototype.postMessage;
    ServiceWorker.prototype.postMessage = function (...message) {
      sessionStorage.setItem("asked", String(performance.now()));
      (post as (...args: unknown[]) => void).apply(this, message);
    };
  });
  await page.reload();
  await expect(page.getByText(nextText)).toBeVisible({ timeout: 40_000 });
  const asked = Number(await page.evaluate(() => sessionStorage.getItem("asked")));
  expect(asked).toBeGreaterThanOrEqual(2000);
});

test("another open tab keeps working on the earlier build", async ({ page, context, build }) => {
  await visitTwice(page, build.url);
  const other = await context.newPage();
  const loads = await countLoads(other);
  await reachWorker(other);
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
  await other.getByRole("main").getByRole("link", { name: "About" }).click();
  await expect(other.getByTestId("core-version")).toHaveText(/^Version \d/);
  // Signing in too: only the shared rules know that this can be no user name.
  expect(await signInTo(other, "l éa")).toBe("bad_user_name");
  expect(await loads()).toBe(1);
  const files = other.workers().map((worker) => new URL(worker.url()).pathname);
  expect(files).toEqual([expect.stringMatching(/^\/assets\/worker-(?!build2)/)]);
});

/** Lets a test talk to the worker of the keeper, as no screen does yet. */
function reachWorker(page: Page) {
  return page.addInitScript(() => {
    const { Worker } = window;
    window.Worker = class extends Worker {
      constructor(...input: ConstructorParameters<typeof Worker>) {
        super(...input);
        Object.assign(window, { keeperWorker: this });
      }
    };
  });
}

/** Asks the keeper to sign someone in, and gives the reason why it does not. */
function signInTo(page: Page, userName: string): Promise<string> {
  return page.evaluate(
    (userName) =>
      new Promise((resolve) => {
        const { keeperWorker } = window as unknown as { keeperWorker: Worker };
        keeperWorker.addEventListener("message", ({ data }) => {
          if (data.id === -1) {
            resolve(data.failure);
          }
        });
        keeperWorker.postMessage({ id: -1, step: "signIn", input: { userName, password: "" } });
      }),
    userName,
  );
}

for (const [when, use] of [
  ["a key was pressed", (page: Page) => page.keyboard.press("Tab")],
  // Assistive technology and voice control can click and fill without a key or a pointer.
  ["something was clicked", (page: Page) => page.evaluate(() => document.body.click())],
  [
    "something was filled in",
    (page: Page) =>
      page.evaluate(() => document.body.dispatchEvent(new Event("input", { bubbles: true }))),
  ],
  [
    "it was opened long ago",
    (page: Page) =>
      page.evaluate(() => {
        performance.now = () => 60_000;
      }),
  ],
] as const) {
  test(`a new build does not reload the page once ${when}`, async ({ page, context, build }) => {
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
    await use(page);
    const before = await loads();
    release();
    await held;
    await soon(async () => (await worker(page)).waiting).toBe(false);
    await soon(async () => (await worker(page)).active).toBe("activated");
    // Loading a page takes at least as long as the reload that must not happen.
    await other.reload();
    await expect(other.getByText(nextText)).toBeVisible();
    await expect(page.getByText(nowText)).toBeVisible();
    expect(await loads()).toBe(before);
  });
}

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
    await soon(() => build.requests.some((request) => request.path === path)).toBe(true);
    await soon(async () => (await worker(page)).caches).toEqual([earlier]);
    await soon(() => worker(page)).toMatchObject({
      installing: false,
      waiting: false,
      active: "activated",
    });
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

test("each address of the app opens from the device", async ({ page, build }) => {
  await visitTwice(page, build.url);
  const before = build.requests.length;
  for (const { path } of screenList) {
    const slash = path === "/" ? path : `${path}/`;
    for (const address of [path, slash, `${slash}?from=bookmark`]) {
      await page.goto(build.url + address);
      await expect(heading(page)).toBeVisible();
    }
  }
  const pages = screenList.flatMap(({ path }) => [path, `${path}/`]);
  expect(build.requests.slice(before).filter(({ path }) => pages.includes(path))).toEqual([]);
});

// A proxy with a login of its own sends the browser back to an address that only it knows.
test("an address of a proxy reaches the server", async ({ page, context, build }) => {
  await visitTwice(page, build.url);
  build.login("/cdn-cgi/access/authorized", "/calendar", "session=new");
  await page.goto(`${build.url}/cdn-cgi/access/authorized?code=1`);
  await expect(heading(page)).toHaveText("Calendar");
  expect(page.url()).toBe(`${build.url}/calendar`);
  expect(await context.cookies()).toContainEqual(
    expect.objectContaining({ name: "session", value: "new" }),
  );
});

/** The addresses of the files that are kept on the device. */
function keptFiles(page: Page) {
  return page.evaluate(async () => {
    const urls: string[] = [];
    for (const name of await caches.keys()) {
      for (const request of await (await caches.open(name)).keys()) {
        urls.push(new URL(request.url).pathname);
      }
    }
    return urls;
  });
}

/** Removes one kept file, as a browser short of room might, and gives its address. */
async function lose(page: Page, file: RegExp): Promise<string> {
  const url = (await keptFiles(page)).find((kept) => file.test(kept));
  if (url === undefined) {
    throw new Error(`Nothing like ${file} is kept.`);
  }
  await page.evaluate(async (url) => {
    for (const name of await caches.keys()) {
      await (await caches.open(name)).delete(url);
    }
  }, url);
  return url;
}

/** Empties the browser's ordinary cache, which could answer in place of the worker's. */
async function emptyOrdinaryCache(page: Page) {
  const session = await page.context().newCDPSession(page);
  await session.send("Network.clearBrowserCache");
}

for (const [what, file] of [
  ["script", /^\/assets\/index-.*\.js$/],
  ["page", /^\/index\.html$/],
] as const) {
  test(`a lost ${what} is kept again`, async ({ page, build }) => {
    await visitTwice(page, build.url);
    const url = await lose(page, file);
    await emptyOrdinaryCache(page);
    await page.reload();
    await expect(heading(page)).toBeVisible();
    await soon(() => keptFiles(page)).toContain(url);
    await build.stop();
    await emptyOrdinaryCache(page);
    await page.reload();
    await expect(heading(page)).toBeVisible();
  });
}

test("a lost icon which the server does not have leaves the copy", async ({ page, build }) => {
  await visitTwice(page, build.url);
  const whole = (await keptFiles(page)).sort();
  const url = await lose(page, /^\/icons\/icon-192\.png$/);
  await emptyOrdinaryCache(page);
  build.spoil(url, "gone");
  const ask = () => page.evaluate((url) => fetch(url).then(({ status }) => status), url);
  expect(await ask()).toBe(404);
  // Once the server has it again, it is kept again, beside all the others.
  build.mend();
  await emptyOrdinaryCache(page);
  expect(await ask()).toBe(200);
  await soon(async () => (await keptFiles(page)).sort()).toEqual(whole);
});

for (const [what, file] of [
  ["script", /^\/assets\/index-.*\.js$/],
  ["rules", /^\/assets\/.*\.wasm$/],
] as const) {
  test(`a copy that lost its ${what}, which the server no longer has, is given up`, async ({
    page,
    build,
  }) => {
    await visitTwice(page, build.url);
    const [earlier] = (await worker(page)).caches;
    await lose(page, file);
    build.upgrade();
    await emptyOrdinaryCache(page);
    // The kept copy names a file that is nowhere any more.
    await page.reload();
    const keptPage = () =>
      page.evaluate(
        async (cacheName) => Boolean(await caches.match("/index.html", { cacheName })),
        earlier ?? "",
      );
    await soon(keptPage).toBe(false);
    await page.reload();
    await expect(page.getByText(nextText)).toBeVisible();
    // The new build is then kept as usual: installed, and used from the next opening on.
    const others = async () => (await worker(page)).caches.filter((name) => name !== earlier);
    await soon(others).toHaveLength(1);
    await soon(async () => (await worker(page)).installing).toBe(false);
    await page.reload();
    // The takeover reloads the page, which can cut off a question asked of it.
    const state = () => worker(page).catch(() => undefined);
    await soon(state, { timeout: 40_000 }).toMatchObject({
      active: "activated",
      waiting: false,
      installing: false,
      caches: [expect.not.stringContaining(earlier ?? "")],
    });
    await build.stop();
    await emptyOrdinaryCache(page);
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

test("the app works when the worker has no room to keep it", async ({ page, context, build }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const session = await context.newCDPSession(page);
  await session.send("Storage.overrideQuotaForOrigin", { origin: build.url, quotaSize: 1000 });
  await page.goto(build.url);
  await expect(heading(page)).toHaveText("Today");
  // The installation fetches the files, cannot keep them, and leaves nothing behind.
  await soon(() => build.requests.some(({ path }) => path === "/icons/icon-512.png")).toBe(true);
  await soon(() => worker(page)).toMatchObject({ caches: [], installing: false });
  expect((await worker(page)).active).toBeUndefined();
  await page.reload();
  await expect(heading(page)).toHaveText("Today");
  expect(errors).toEqual([]);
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
