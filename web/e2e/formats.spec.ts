import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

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
