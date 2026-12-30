// The language of the app, and the country whose dates and numbers one is used to.
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { expect, type Page } from "@playwright/test";
import { test } from "./signed-in.ts";
import { choicesKept, refuseStorage } from "./storage.ts";

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const html = (page: Page) => page.locator("html");
const language = (page: Page) => page.getByRole("group", { name: /^(Language|Langue)$/ });
const spoken = (page: Page, name: string) => language(page).getByRole("radio", { name });
const country = (page: Page) => page.getByRole("combobox", { name: /^(Country|Pays)$/ });
/** "Dates and numbers", the section around the list of countries. */
const section = (page: Page) => page.locator("section", { has: country(page) });
const example = (page: Page) => section(page).getByRole("status");
const area = (page: Page, name: string) =>
  page.getByRole("navigation").getByRole("link", { name, exact: true });
/** The countries of the list, without the first choice, which is none. */
const countryNames = async (page: Page) =>
  (await country(page).locator("option").allTextContents()).slice(1);

/** A code for each language file, so that a contributed language needs no change here. */
const languageFiles = readdirSync(join(import.meta.dirname, "..", "src", "languages"))
  .filter((file) => file.endsWith(".json"))
  .map((file) => file.slice(0, -".json".length));

// The build gives the French texts a file of their own, named after them.
const frenchFile = /\/fr-[^/]*\.js$/;

/** Opens Household on Monday 28 December 2026, so that the example does not change with the day. */
async function open(page: Page) {
  await page.clock.setFixedTime(new Date("2026-12-28T09:00:00"));
  await page.goto("/household");
  await expect(heading(page)).toBeVisible();
}

/** Counts how often the tab loads a page, in the tab itself. */
async function countLoads(page: Page) {
  await page.addInitScript(() => {
    sessionStorage.setItem("loads", String(Number(sessionStorage.getItem("loads")) + 1));
  });
  return () => page.evaluate(() => Number(sessionStorage.getItem("loads")));
}

test("choosing French changes every text at once, and lasts", async ({ page }) => {
  const loads = await countLoads(page);
  await open(page);
  // Each language is named in its own words, and marked as such.
  const labels = language(page).locator("label");
  await expect(labels).toHaveCount(languageFiles.length + 1);
  await expect(labels.last()).toHaveText("Same as device");
  const offered = await labels.evaluateAll((all) =>
    all.slice(0, -1).map((label) => ({
      code: label.getAttribute("lang") ?? "",
      name: label.textContent ?? "",
    })),
  );
  expect(offered.map(({ code }) => code).sort()).toEqual([...languageFiles].sort());
  // In the order of the app's language.
  const names = offered.map(({ name }) => name);
  expect(names).toEqual(names.toSorted(new Intl.Collator("en").compare));
  await expect(language(page).locator("label", { hasText: "Français" })).toHaveText("Français");
  await expect(language(page).locator("label", { hasText: "Français" })).toHaveAttribute(
    "lang",
    "fr",
  );
  await expect(language(page).locator("label", { hasText: "English" })).toHaveAttribute(
    "lang",
    "en",
  );
  await expect(spoken(page, "Same as device")).toBeChecked();

  const french = async () => {
    await expect(heading(page)).toHaveText("Foyer");
    await expect(page).toHaveTitle("Foyer – Ritournelle");
    await expect(html(page)).toHaveAttribute("lang", "fr");
    await expect(area(page, "Aujourd’hui")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Passer au tableau/ })).toBeVisible();
    await expect(spoken(page, "Français")).toBeChecked();
  };
  await spoken(page, "Français").check();
  await french();
  expect(await loads()).toBe(1);
  await page.reload();
  await french();
});

test.describe("in a French browser", () => {
  test.use({ locale: "fr-FR" });

  test("Same as device gives the decision back to the browser, also when it changes", async ({
    page,
  }) => {
    await page.addInitScript(() => {
      let languages = ["fr-FR"];
      Object.defineProperty(navigator, "languages", { get: () => languages });
      Object.assign(window, {
        speak: (next: string[]) => {
          languages = next;
          window.dispatchEvent(new Event("languagechange"));
        },
      });
    });
    const speak = (languages: string[]) =>
      page.evaluate((next) => {
        (window as unknown as { speak(next: string[]): void }).speak(next);
      }, languages);
    await open(page);

    await spoken(page, "English").check();
    await expect(heading(page)).toHaveText("Household");
    // A language that was chosen stays; the country still follows the browser.
    await speak(["en-US"]);
    await expect(example(page)).toContainText("12/28/2026");
    await speak(["fr-FR"]);
    await expect(heading(page)).toHaveText("Household");
    await expect(example(page)).toContainText("28/12/2026");

    await spoken(page, "Same as device").check();
    await expect(heading(page)).toHaveText("Foyer");
    expect(await choicesKept(page)).toEqual({});
    await speak(["en-US"]);
    await expect(heading(page)).toHaveText("Household");
    await expect(html(page)).toHaveAttribute("lang", "en");
    await expect(example(page)).toContainText("Monday, December 28, 12/28/2026");
  });
});

test("English with the format of France, and of the United States", async ({ page }) => {
  await open(page);
  await expect(country(page).locator("option").first()).toHaveText("Same as device");
  await country(page).selectOption({ label: "France" });
  // Announced politely when it changes.
  await expect(example(page)).toHaveText(
    "Monday 28 December, 28/12/2026, 14:30, 1 000,5. Weeks start on Monday.",
  );
  await country(page).selectOption({ label: "United States" });
  await expect(example(page)).toHaveText(
    "Monday, December 28, 12/28/2026, 2:30 PM, 1,000.5. Weeks start on Sunday.",
  );
  await country(page).selectOption({ label: "France" });
  await page.reload();
  await expect(country(page)).toHaveValue("FR");

  // The same in French.
  await spoken(page, "Français").check();
  await expect(example(page)).toHaveText(
    "lundi 28 décembre, 28/12/2026, 14:30, 1 000,5. Les semaines commencent le lundi.",
  );
  await country(page).selectOption({ label: "Comme l’appareil" });
  await expect(country(page)).toHaveValue("");
  await expect(example(page)).toContainText("12/28/2026");
});

test("countries are listed by their names in the language of the app", async ({ page }) => {
  await open(page);
  const english = await countryNames(page);
  expect(english).toEqual([...english].sort((a, b) => a.localeCompare(b, "en")));
  expect(english.indexOf("Austria")).toBeLessThan(english.indexOf("Germany"));

  await spoken(page, "Français").check();
  await expect(heading(page)).toHaveText("Foyer");
  const french = await countryNames(page);
  expect(french).toHaveLength(english.length);
  expect(french).toEqual([...french].sort((a, b) => a.localeCompare(b, "fr")));
  expect(french.indexOf("Allemagne")).toBeLessThan(french.indexOf("Autriche"));
  // As French sorts, and not by the codes of the letters, which would put É after Z.
  expect(french.indexOf("États-Unis")).toBeLessThan(french.indexOf("France"));
});

test("an open notice and another tab follow the language", async ({ page, context }) => {
  // An iPhone, so that there is a notice on the screen.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "standalone", { get: () => false });
    Object.defineProperty(navigator, "maxTouchPoints", { get: () => 5 });
  });
  // What this version does not have counts as no choice.
  await page.addInitScript(() => {
    if (sessionStorage.getItem("spoiled") === null) {
      sessionStorage.setItem("spoiled", "");
      localStorage.setItem("ritournelle.language", "tlh");
      localStorage.setItem("ritournelle.region", "XX");
    }
  });
  await open(page);
  await expect(heading(page)).toHaveText("Household");
  await expect(spoken(page, "Same as device")).toBeChecked();
  await expect(country(page)).toHaveValue("");
  const other = await context.newPage();
  await open(other);

  await spoken(page, "Français").check();
  await country(page).selectOption("CH");
  const notice = page.getByRole("region", { name: "Installation" });
  await expect(notice).toContainText("Gardez Ritournelle à portée de main");
  await expect(notice.getByRole("button", { name: "Fermer" })).toBeVisible();

  await expect(heading(other)).toHaveText("Foyer");
  await expect(other).toHaveTitle("Foyer – Ritournelle");
  await expect(html(other)).toHaveAttribute("lang", "fr");
  await expect(spoken(other, "Français")).toBeChecked();
  await expect(country(other)).toHaveValue("CH");
  await expect(example(other)).toContainText("28.12.2026");
});

test("the last tap wins, and no text is in two languages meanwhile", async ({ page }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route(frenchFile, async (route) => {
    await held;
    await route.continue();
  });
  await open(page);
  const asked = page.waitForRequest(frenchFile);
  await spoken(page, "Français").check();
  await asked;
  // Chosen at once; the texts wait for their file, all of them.
  await expect(spoken(page, "Français")).toBeChecked();
  await expect(heading(page)).toHaveText("Household");
  await expect(html(page)).toHaveAttribute("lang", "en");
  await expect(example(page)).toContainText("Weeks start on");

  await spoken(page, "English").check();
  const answered = page.waitForResponse(frenchFile);
  release();
  await (await answered).finished();
  // Time enough for the page to read the file, and to draw if it wrongly did.
  await page.waitForTimeout(300);
  await expect(heading(page)).toHaveText("Household");
  await expect(html(page)).toHaveAttribute("lang", "en");
  await expect(spoken(page, "English")).toBeChecked();
});

test("another tap while the server is asked leads to no reload", async ({ page }) => {
  const loads = await countLoads(page);
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route(frenchFile, (route) => route.fulfill({ status: 404 }));
  await page.route("**/api/health", async (route) => {
    await held;
    await route.continue();
  });
  await open(page);
  const asked = page.waitForRequest("**/api/health");
  await spoken(page, "Français").click();
  await asked;
  await spoken(page, "English").click();
  release();
  // Time enough for a load, if the page wrongly asked for one.
  await page.waitForTimeout(500);
  await expect(spoken(page, "English")).toBeChecked();
  expect(await loads()).toBe(1);
});

test("a language whose file is gone from the server still arrives", async ({ page }) => {
  const loads = await countLoads(page);
  // As after an upgrade: the file that this page names is not there, and the next page's is.
  let gone = true;
  await page.route(frenchFile, (route) => {
    const answer = gone ? route.fulfill({ status: 404 }) : route.continue();
    gone = false;
    return answer;
  });
  await open(page);
  await spoken(page, "Français").check();
  await expect(heading(page)).toHaveText("Foyer");
  await expect(html(page)).toHaveAttribute("lang", "fr");
  await expect(spoken(page, "Français")).toBeChecked();
  expect(await loads()).toBe(2);
});

for (const [storageIs, checked] of [
  ["kept", "Français"],
  // The choice is lost with the page.
  ["refused", "Same as device"],
] as const) {
  test(`a file that stays away loads the page again once only, storage ${storageIs}`, async ({
    page,
  }) => {
    if (storageIs === "refused") {
      await refuseStorage(page);
    }
    const loads = await countLoads(page);
    let gone = true;
    await page.route(frenchFile, (route) =>
      gone ? route.fulfill({ status: 404 }) : route.continue(),
    );
    await open(page);
    const reloaded = page.waitForEvent("load");
    // Not `check()`, which would click again on the next page if that one has nothing checked.
    await spoken(page, "Français").click();
    await reloaded;
    await expect(spoken(page, checked)).toBeChecked();
    await expect(heading(page)).toHaveText("Household");
    await expect(html(page)).toHaveAttribute("lang", "en");
    // Long enough for another load, if the opening page asked for one.
    await page.waitForTimeout(500);
    expect(await loads()).toBe(2);
    // Another tap asks again, also on the choice that is checked already.
    gone = false;
    await spoken(page, "Français").click();
    await expect(heading(page)).toHaveText("Foyer");
  });
}

for (const [when, cut, mend] of [
  [
    "there is no network",
    (page: Page) => page.context().setOffline(true),
    (page: Page) => page.context().setOffline(false),
  ],
  [
    "a proxy answers for a server that is down",
    async (page: Page) => {
      await page.route(frenchFile, (route) => route.fulfill({ status: 502 }));
      await page.route("**/api/health", (route) => route.fulfill({ status: 502 }));
    },
    (page: Page) => page.unrouteAll(),
  ],
] as const) {
  // Without the service worker, loading again would end on the browser's own error page.
  test(`when ${when}, a tap on a language stays in the app`, async ({ page }) => {
    const loads = await countLoads(page);
    await open(page);
    await cut(page);
    const asked = Promise.race([
      page.waitForEvent("requestfailed", (request) => request.url().endsWith("/api/health")),
      page.waitForResponse("**/api/health"),
    ]);
    await spoken(page, "Français").click();
    await asked;
    // Time enough for a load, if the answer wrongly led to one.
    await page.waitForTimeout(500);
    await expect(heading(page)).toHaveText("Household");
    await expect(spoken(page, "Français")).toBeChecked();
    expect(await loads()).toBe(1);

    await mend(page);
    await spoken(page, "Français").click();
    await expect(heading(page)).toHaveText("Foyer");
  });
}

test("every choice works without storage until the page closes", async ({ page }) => {
  await refuseStorage(page);
  await open(page);
  await spoken(page, "Français").check();
  await country(page).selectOption("US");
  await page.locator("summary").click();
  const time = page.getByRole("combobox", { name: "Heure" });
  await time.selectOption("24");
  await expect(example(page)).toContainText("14:30");
  await area(page, "Aujourd’hui").click();
  await expect(heading(page)).toHaveText("Aujourd’hui");
  await area(page, "Foyer").click();
  await expect(spoken(page, "Français")).toBeChecked();
  await expect(country(page)).toHaveValue("US");
  await expect(example(page)).toContainText("12/28/2026, 14:30");
  // Open, as something is changed.
  await expect(time).toHaveValue("24");
  // Given back to the country, although nothing can be removed from the storage.
  await time.selectOption("");
  await expect(example(page)).toContainText("12/28/2026, 2:30 PM");
});

test("on the narrowest phone the list fits its column and is large enough", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 700 });
  await open(page);
  await spoken(page, "Français").check();
  await expect(heading(page)).toHaveText("Foyer");
  await country(page).selectOption("NZ");
  const box = await country(page).boundingBox();
  // A paragraph is as wide as the column.
  const column = await example(page).boundingBox();
  expect(box?.height).toBeGreaterThanOrEqual(44);
  expect(box?.x).toBeGreaterThanOrEqual(column?.x ?? Number.NaN);
  expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(
    (column?.x ?? 0) + (column?.width ?? 0),
  );
  await expect(country(page)).toHaveCSS("font-size", "18px");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
});
