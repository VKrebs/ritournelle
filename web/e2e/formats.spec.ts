import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import { refuseStorage } from "./storage.ts";

const regions: Record<string, { languages: string[]; firstDay: number; writesLike?: string }> =
  JSON.parse(readFileSync(join(import.meta.dirname, "..", "src", "regions.json"), "utf8"));

// Node cannot tell the first day of the week, so the table of countries is checked in a browser.
test("the first day of the week is the one that the browser's data gives", async ({ page }) => {
  await page.goto("/");
  const found = await page.evaluate((codes) => {
    type Weeks = Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    return codes.map((code) => {
      const locale = new Intl.Locale("und", { region: code }) as Weeks;
      return [code, (locale.getWeekInfo?.() ?? locale.weekInfo)?.firstDay];
    });
  }, Object.keys(regions));
  expect(Object.fromEntries(found)).toEqual(
    Object.fromEntries(Object.entries(regions).map(([code, { firstDay }]) => [code, firstDay])),
  );
});

// A browser without the data of a language would quietly write as its own language does.
test("the browser can format every locale of the table of countries", async ({ page }) => {
  await page.goto("/");
  const locales = Object.entries(regions).flatMap(([code, { languages, writesLike }]) =>
    writesLike ? [writesLike] : languages.map((language) => `${language}-${code}`),
  );
  const unknown = await page.evaluate(
    (all) =>
      all.filter(
        (locale) =>
          Intl.DateTimeFormat.supportedLocalesOf(locale).length === 0 ||
          Intl.NumberFormat.supportedLocalesOf(locale).length === 0,
      ),
    locales,
  );
  expect(unknown).toEqual([]);
});

const example = (page: Page) => page.getByRole("main").getByRole("status");
const country = (page: Page) => page.getByRole("combobox", { name: /^(Country|Pays)$/ });
const part = (page: Page) => page.locator("details");
const summary = (page: Page) => page.locator("summary");
const list = (page: Page, name: string) => page.getByRole("combobox", { name, exact: true });
const choices = (page: Page, name: string) => list(page, name).locator("option");
const lists = ["First day of the week", "Short dates", "Time", "Numbers"];
const choose = (page: Page, name: string, label: string) =>
  list(page, name).selectOption({ label });
const storage = (page: Page) => page.evaluate(() => ({ ...localStorage }));

/**
 * Opens Household on a Wednesday in March: the line under the country follows the day, and the
 * examples of the lists do not.
 */
async function open(page: Page) {
  await page.clock.setFixedTime(new Date("2026-03-04T09:00:00"));
  await page.goto("/household");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

async function openSpain(page: Page) {
  await open(page);
  await country(page).selectOption("ES");
  await summary(page).click();
}

const spain = "Wednesday 4 March, 04/03/2026, 14:30, 1000,5. Weeks start on Monday.";

test("weeks can start on Sunday in Spain, and nothing else changes", async ({ page }) => {
  await open(page);
  await expect(part(page)).not.toHaveAttribute("open");
  await summary(page).click();
  await expect(summary(page)).toHaveText("Personalise");
  // Without a chosen country, it is the device's.
  await expect(choices(page, "First day of the week").first()).toHaveText(
    "Same as country: Sunday",
  );
  await country(page).selectOption("ES");
  for (const [name, offered] of [
    ["First day of the week", ["Same as country: Monday", "Monday", "Saturday", "Sunday"]],
    [
      "Short dates",
      ["Same as country: 28/12/2026", "28/12/2026", "12/28/2026", "2026-12-28", "28.12.2026"],
    ],
    ["Time", ["Same as country: 14:30", "14:30", "2:30 PM"]],
    ["Numbers", ["Same as country: 1000,5", "1 000,5", "1,000.5", "1.000,5", "1'000.5"]],
  ] as const) {
    await expect(choices(page, name)).toHaveText([...offered]);
    await expect(list(page, name)).toHaveValue("");
  }
  await expect(example(page)).toHaveText(spain);
  await choose(page, "First day of the week", "Sunday");
  await expect(example(page)).toHaveText(spain.replace("Monday.", "Sunday."));
});

test("a personal choice stays with another country, until it is given back", async ({ page }) => {
  await openSpain(page);
  await choose(page, "First day of the week", "Sunday");
  await country(page).selectOption("FR");
  await expect(example(page)).toHaveText(
    "Wednesday 4 March, 04/03/2026, 14:30, 1 000,5. Weeks start on Sunday.",
  );
  await expect(list(page, "First day of the week")).toHaveValue("7");
  await expect(choices(page, "First day of the week").first()).toHaveText(
    "Same as country: Monday",
  );
  await expect(list(page, "Numbers")).toHaveValue("");

  // The same as the country's is a choice too, and lasts when the country changes.
  await choose(page, "First day of the week", "Monday");
  await country(page).selectOption("US");
  await expect(example(page)).toContainText("Weeks start on Monday.");

  await choose(page, "First day of the week", "Same as country: Sunday");
  await expect(example(page)).toContainText("Weeks start on Sunday.");
  expect(await storage(page)).toEqual({ "ritournelle.region": "US" });
});

test("the example comes before the part, which says how much is changed", async ({ page }) => {
  await openSpain(page);
  const line = await example(page).elementHandle();
  expect(
    await summary(page).evaluate((summary, line) => line?.compareDocumentPosition(summary), line),
  ).toBe(4); // Node.DOCUMENT_POSITION_FOLLOWING
  await expect(summary(page)).toHaveText("Personalise");
  await choose(page, "Time", "2:30 PM");
  await expect(summary(page)).toHaveText("Personalise (1 change)");
  await choose(page, "Numbers", "1,000.5");
  await summary(page).click();
  await expect(summary(page)).toHaveText("Personalise (2 changes)");

  await page.getByRole("radio", { name: "Français" }).check();
  await expect(summary(page)).toHaveText("Personnaliser (2 changements)");
  await summary(page).click();
  await choose(page, "Nombres", "Comme le pays : 1000,5");
  await expect(summary(page)).toHaveText("Personnaliser (1 changement)");
  await choose(page, "Heure", "Comme le pays : 14:30");
  // French counts none as one, so none has a text of its own.
  await expect(summary(page)).toHaveText("Personnaliser");
});

test("on the narrowest phone, every choice of every country is read whole", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 700 });
  await open(page);
  await summary(page).click();
  for (const language of ["English", "Français"]) {
    await page.getByRole("radio", { name: language }).check();
    await expect(summary(page)).toHaveText(/^Person(alise|naliser)$/);
    const cut: string[] = [];
    for (const region of Object.keys(regions)) {
      await country(page).selectOption(region);
      // A list that is left to take its own width is as wide as its longest choice needs.
      const found = await part(page)
        .locator("select")
        .evaluateAll((fields) =>
          (fields as HTMLSelectElement[]).flatMap((field) => {
            const shown = field.offsetWidth;
            field.style.width = "max-content";
            field.style.maxWidth = "none";
            const needed = field.offsetWidth;
            field.removeAttribute("style");
            return needed > shown ? [`${field.options[0]?.text}: ${needed} > ${shown}`] : [];
          }),
        );
      cut.push(...found.map((list) => `${region} ${list}`));
    }
    expect(cut).toEqual([]);
  }
});

test("each part changes the example and the date in words at once", async ({ page }) => {
  await openSpain(page);
  await choose(page, "Short dates", "12/28/2026");
  await expect(example(page)).toHaveText(
    "Wednesday, March 4, 03/04/2026, 14:30, 1000,5. Weeks start on Monday.",
  );
  await choose(page, "Time", "2:30 PM");
  await expect(example(page)).toContainText("03/04/2026, 2:30 PM, 1000,5.");
  await choose(page, "Numbers", "1,000.5");
  await expect(example(page)).toContainText("2:30 PM, 1,000.5.");
});

test("personal choices last and reach another tab", async ({ page, context }) => {
  await openSpain(page);
  const other = await context.newPage();
  await open(other);
  await choose(page, "First day of the week", "Saturday");
  await choose(page, "Short dates", "2026-12-28");
  await choose(page, "Time", "2:30 PM");
  await choose(page, "Numbers", "1.000,5");
  expect(await storage(page)).toEqual({
    "ritournelle.region": "ES",
    "ritournelle.first-day": "6",
    "ritournelle.dates": "2026-12-28",
    "ritournelle.hours": "12",
    "ritournelle.numbers": "1.000,5",
  });
  const chosen = "Wednesday 4 March, 2026-03-04, 2:30 PM, 1.000,5. Weeks start on Saturday.";
  await expect(example(other)).toHaveText(chosen);
  // The part was drawn with nothing changed, so it stays closed.
  await expect(part(other)).not.toHaveAttribute("open");
  await page.reload();
  await expect(example(page)).toHaveText(chosen);
  await expect(part(page)).toHaveAttribute("open");
  await expect(list(page, "Numbers")).toHaveValue("1.000,5");
});

test("personal choices work without storage until the page closes", async ({ page }) => {
  await refuseStorage(page);
  await openSpain(page);
  await choose(page, "Time", "2:30 PM");
  await expect(example(page)).toContainText("2:30 PM");
  const area = (name: string) => page.getByRole("navigation").getByRole("link", { name });
  await area("Today").click();
  await area("Household").click();
  await expect(list(page, "Time")).toHaveValue("12");
  await expect(part(page)).toHaveAttribute("open");
  await choose(page, "Time", "Same as country: 14:30");
  await expect(example(page)).toHaveText(spain);
});

test("a kept value that is no choice counts as none", async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem("ritournelle.region", "ES");
    localStorage.setItem("ritournelle.first-day", "2");
    localStorage.setItem("ritournelle.dates", "toString");
    localStorage.setItem("ritournelle.hours", "13");
    localStorage.setItem("ritournelle.numbers", "");
  });
  await open(page);
  await expect(example(page)).toHaveText(spain);
  await expect(part(page)).not.toHaveAttribute("open");
  await summary(page).click();
  for (const name of lists) {
    await expect(list(page, name)).toHaveValue("");
  }
});

test("the part works with the keyboard, and stays as it is left", async ({ page }) => {
  await open(page);
  await country(page).focus();
  await page.keyboard.press("Tab");
  await expect(summary(page)).toBeFocused();
  expect((await summary(page).boundingBox())?.height).toBeGreaterThanOrEqual(44);
  await expect(list(page, "Time")).toBeHidden();
  await page.keyboard.press("Enter");
  await expect(part(page)).toHaveAttribute("open");
  await page.keyboard.press("Tab");
  await expect(list(page, "First day of the week")).toBeFocused();
  await choose(page, "First day of the week", "Saturday");
  await summary(page).focus();
  await page.keyboard.press("Space");
  await expect(part(page)).not.toHaveAttribute("open");
  // Drawn again, in another language: still closed, although something is changed.
  await page.getByRole("radio", { name: "Français" }).check();
  await expect(summary(page)).toHaveText("Personnaliser (1 changement)");
  await expect(part(page)).not.toHaveAttribute("open");
});

test("in French, a day's name starts with a capital only where it stands alone", async ({
  page,
}) => {
  await open(page);
  await page.getByRole("radio", { name: "Français" }).check();
  await country(page).selectOption("ES");
  await summary(page).click();
  await expect(choices(page, "Premier jour de la semaine")).toHaveText([
    "Comme le pays : lundi",
    "Lundi",
    "Samedi",
    "Dimanche",
  ]);
  await expect(choices(page, "Dates courtes").first()).toHaveText("Comme le pays : 28/12/2026");
  await expect(choices(page, "Heure")).toHaveText(["Comme le pays : 14:30", "14:30", "2:30 PM"]);
  await expect(choices(page, "Nombres").first()).toHaveText("Comme le pays : 1000,5");
});

test("the lists stand below each other on a phone, and in two columns with room", async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 700 });
  await openSpain(page);
  const places = () =>
    Promise.all(
      lists.map(async (name) => {
        const box = await list(page, name).boundingBox();
        if (box === null) {
          throw new Error(`The list "${name}" is not on the screen.`);
        }
        return box;
      }),
    );
  const columns = async () => new Set((await places()).map((box) => box.x)).size;
  expect(await columns()).toBe(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  for (const box of await places()) {
    expect(box.height).toBeGreaterThanOrEqual(44);
  }
  await page.setViewportSize({ width: 1280, height: 800 });
  expect(await columns()).toBe(2);
});
