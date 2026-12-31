// The two notices: the warning about an address without HTTPS, and how to install on an iPhone.
import AxeBuilder from "@axe-core/playwright";
import {
  type Browser,
  type BrowserContext,
  chromium,
  expect,
  type Locator,
  type Page,
} from "@playwright/test";
import { test as base } from "./signed-in.ts";
import { choicesKept } from "./storage.ts";

const words = {
  "en-US": {
    warning:
      "This address is not protected by HTTPS: what is sent could be read on the way. So nobody can sign in here, and passkeys, notifications and offline use do not work either. The person who runs this server can turn HTTPS on.",
    hint: 'Keep Ritournelle at hand: open the Share menu, then choose "Add to Home Screen".',
    close: "Close",
    warningName: "Warning",
    hintName: "Installation",
    knows: "What this server knows",
  },
  "fr-FR": {
    warning:
      "Cette adresse n’est pas protégée par HTTPS : ce qui est envoyé pourrait être lu en chemin. Personne ne peut donc se connecter ici, et les clés d’accès, les notifications et l’utilisation hors ligne ne fonctionnent pas non plus. La personne qui gère ce serveur peut activer HTTPS.",
    hint: "Gardez Ritournelle à portée de main : ouvrez le menu Partager, puis choisissez « Sur l’écran d’accueil ».",
    close: "Fermer",
    warningName: "Avertissement",
    hintName: "Installation",
    knows: "Ce que sait ce serveur",
  },
} as const;

const heading = (page: Page) => page.getByRole("heading", { level: 1 });

/**
 * Makes the browser say what Apple's says: whether the app was opened from the Home Screen, and how
 * many fingers its screen feels, which is none on a Mac.
 */
const appleSays = (page: Page, standalone: boolean, fingers = 5) =>
  page.addInitScript(
    (said) => {
      Object.defineProperty(navigator, "standalone", { get: () => said.standalone });
      Object.defineProperty(navigator, "maxTouchPoints", { get: () => said.fingers });
    },
    { standalone, fingers },
  );

type Insecure = (locale?: keyof typeof words) => Promise<Page>;

/** A browser that reaches this server under a name that is not this machine's, over plain HTTP. */
const test = base.extend<{ insecure: Insecure }, { insecureBrowser: Browser }>({
  // Starting a browser takes long, so each worker starts one, and each test has its own context.
  insecureBrowser: [
    async ({ browserName: _ }, use) => {
      const browser = await chromium.launch({
        executablePath: process.env.CHROME_PATH,
        args: ["--host-resolver-rules=MAP ritournelle.test 127.0.0.1", "--no-proxy-server"],
      });
      await use(browser);
      await browser.close();
    },
    { scope: "worker" },
  ],
  insecure: async ({ baseURL, insecureBrowser }, use) => {
    const contexts: BrowserContext[] = [];
    await use(async (locale = "en-US") => {
      const context = await insecureBrowser.newContext({
        baseURL: `http://ritournelle.test:${new URL(baseURL ?? "").port}`,
        locale,
        serviceWorkers: "block",
        viewport: { width: 360, height: 800 },
      });
      contexts.push(context);
      return context.newPage();
    });
    for (const context of contexts) {
      await context.close();
    }
  },
});

/** The notice lies between the header and the screen, and what is at the end is clear of it. */
async function expectInTheFlow(page: Page, name: string, end: Locator) {
  const boxes = await Promise.all(
    [page.getByRole("banner"), page.getByRole("region", { name }), heading(page), end].map((part) =>
      part.boundingBox(),
    ),
  );
  const [header, notice, title, last] = boxes.map((box) => {
    if (box === null) {
      throw new Error("A part of the page is not shown.");
    }
    return { top: box.y, bottom: box.y + box.height };
  }) as { top: number; bottom: number }[] as [
    { top: number; bottom: number },
    { top: number; bottom: number },
    { top: number; bottom: number },
    { top: number; bottom: number },
  ];
  expect(notice.top).toBeGreaterThanOrEqual(header.bottom);
  expect(notice.bottom).toBeLessThanOrEqual(title.top);
  expect(notice.bottom).toBeLessThanOrEqual(last.top);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(360);
}

/** The button of a notice is a target large enough for a finger. */
async function expectTarget(page: Page, close: string) {
  const box = await page.getByRole("button", { name: close, exact: true }).boundingBox();
  expect(box?.width).toBeGreaterThanOrEqual(44);
  expect(box?.height).toBeGreaterThanOrEqual(44);
}

test("without HTTPS the screen says why nobody can sign in, and asks for nothing", async ({
  insecure,
}) => {
  const page = await insecure();
  await page.goto("/calendar");
  expect(await page.evaluate(() => window.isSecureContext)).toBe(false);
  await expect(heading(page)).toHaveText("Welcome back");
  // Once, in the screen itself.
  await expect(page.getByText(words["en-US"].warning)).toHaveCount(1);
  await expect(page.getByRole("main")).toContainText(words["en-US"].warning);
  await expect(page.locator("input")).toHaveCount(0);
});

test("the pages that need no account warn without HTTPS", async ({ insecure }) => {
  const page = await insecure();
  const words_ = words["en-US"];
  await page.goto("/about");
  const warning = page.getByRole("region", { name: words_.warningName });
  await expect(warning).toContainText(words_.warning);
  // It stays on every such page until it is closed.
  await page.getByRole("main").getByRole("link", { name: words_.knows }).click();
  await expect(heading(page)).toHaveText(words_.knows);
  await expect(warning).toContainText(words_.warning);

  await warning.getByRole("button", { name: words_.close }).click();
  await expect(warning).toHaveCount(0);
  await expect(heading(page)).toBeFocused();
  await page.goBack();
  await expect(heading(page)).toHaveText("About");
  // Closing it is kept nowhere.
  expect(await page.evaluate(() => ({ ...sessionStorage }))).toEqual({});
  expect(Object.keys(await choicesKept(page))).toEqual(["ritournelle.source"]);

  await page.reload();
  await expect(warning).toContainText(words_.warning);
});

test("without HTTPS, an iPhone shows the warning alone", async ({ insecure }) => {
  const page = await insecure();
  await appleSays(page, false);
  await page.goto("/about");
  await expect(page.getByText(words["en-US"].warning)).toBeVisible();
  await expect(page.getByText(words["en-US"].hint)).toHaveCount(0);
  // Not even once the warning is gone: an app installed from here would not work offline.
  await page.getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("region")).toHaveCount(0);
});

test("no warning on localhost", async ({ page }) => {
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  expect(await page.evaluate(() => window.isSecureContext)).toBe(true);
  await expect(page.getByText(words["en-US"].warning)).toHaveCount(0);
});

test("an iPhone shows how to install, until told not to", async ({ page, context }) => {
  await appleSays(page, false);
  await page.goto("/");
  const hint = page.getByRole("region", { name: "Installation" });
  await expect(hint).toContainText(words["en-US"].hint);

  await hint.getByRole("button", { name: "Close" }).click();
  await expect(hint).toHaveCount(0);
  await expect(heading(page)).toBeFocused();

  await page.reload();
  await expect(heading(page)).toBeVisible();
  await expect(hint).toHaveCount(0);
  const reopened = await context.newPage();
  await appleSays(reopened, false);
  await reopened.goto("/");
  await expect(heading(reopened)).toBeVisible();
  await expect(reopened.getByText(words["en-US"].hint)).toHaveCount(0);
  expect(Object.keys(await choicesKept(page))).toEqual(["ritournelle.install-hint"]);
});

test("the hint closes also when the browser refuses its storage", async ({ page }) => {
  await appleSays(page, false);
  await page.addInitScript(() => {
    Storage.prototype.setItem = () => {
      throw new DOMException("Full.", "QuotaExceededError");
    };
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("region")).toHaveCount(0);
});

for (const [what, standalone] of [
  ["an installed app", true],
  ["another browser", undefined],
] as const) {
  test(`${what} shows no hint`, async ({ page }) => {
    if (standalone !== undefined) {
      await appleSays(page, standalone);
    }
    await page.goto("/");
    await expect(heading(page)).toBeVisible();
    expect(await page.evaluate(() => "standalone" in navigator)).toBe(standalone !== undefined);
    await expect(page.getByText(words["en-US"].hint)).toHaveCount(0);
  });
}

test("Apple's browser on a device without a touch screen shows no hint", async ({ page }) => {
  await appleSays(page, false, 0);
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  await expect(page.getByText(words["en-US"].hint)).toHaveCount(0);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the warning has no accessibility fault, ${colorScheme}`, async ({ insecure }) => {
    const page = await insecure();
    await page.emulateMedia({ colorScheme });
    await page.goto("/about");
    await expect(page.getByText(words["en-US"].warning)).toBeVisible();
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    expect(violations).toEqual([]);
  });
}

// One at a time, as the two never show together.
for (const locale of ["en-US", "fr-FR"] as const) {
  const { warning, hint, warningName, hintName, close } = words[locale];

  test(`the warning covers nothing of the screen, ${locale}`, async ({ insecure }) => {
    const page = await insecure(locale);
    await page.goto("/about");
    await expect(page.getByRole("region", { name: warningName })).toContainText(warning);
    await expectInTheFlow(page, warningName, page.locator("svg").last());
    await expectTarget(page, close);
  });

  test.describe(`in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 800 } });

    test("the hint covers neither the screen nor the navigation", async ({ page }) => {
      await appleSays(page, false);
      await page.goto("/");
      await expect(page.getByRole("region", { name: hintName })).toContainText(hint);
      await expectInTheFlow(page, hintName, page.getByRole("navigation"));
      await expectTarget(page, close);
    });
  });
}

// The words do not change what is checked, so one language is enough.
for (const colorScheme of ["light", "dark"] as const) {
  test(`the hint has no accessibility fault, ${colorScheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme });
    await appleSays(page, false);
    await page.goto("/");
    await expect(page.getByText(words["en-US"].hint)).toBeVisible();
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    expect(violations).toEqual([]);
  });
}
