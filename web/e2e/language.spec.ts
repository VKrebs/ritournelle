import { expect, type Page, test } from "@playwright/test";

/** Opens the page where it has a word to show: without the shared rules, it says so. */
async function open(page: Page): Promise<string[]> {
  const files: string[] = [];
  page.on("request", (request) => files.push(new URL(request.url()).pathname));
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/about");
  return files;
}

async function expectLanguage(page: Page, language: "en" | "fr") {
  const word =
    language === "fr" ? "La version n’est pas disponible." : "The version is not available.";
  await expect(page.getByTestId("core-version")).toHaveText(word);
  await expect(page.locator("html")).toHaveAttribute("lang", language);
}

// The build gives the French texts a file of their own, named after them.
const frenchFile = /\/fr-[^/]*\.js$/;

for (const [locale, language] of [
  ["fr-FR", "fr"],
  ["fr-CA", "fr"],
  ["en-GB", "en"],
  ["de-DE", "en"],
] as const) {
  test.describe(`a browser in ${locale}`, () => {
    test.use({ locale });

    test(`gets the app in ${language}, and no other language`, async ({ page }) => {
      const files = await open(page);
      await expectLanguage(page, language);
      expect(files.filter((file) => frenchFile.test(file))).toHaveLength(language === "fr" ? 1 : 0);
    });
  });
}

test("the first supported language wins", async ({ page }) => {
  // Playwright gives a browser one language only.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "languages", { get: () => ["de", "fr", "en"] });
  });
  await open(page);
  await expectLanguage(page, "fr");
});

test.describe("when the French file cannot load", () => {
  test.use({ locale: "fr-FR" });

  test("the app falls back to English", async ({ page }) => {
    let refused = 0;
    await page.route(frenchFile, (route) => {
      refused += 1;
      return route.abort();
    });
    await open(page);
    await expectLanguage(page, "en");
    expect(refused).toBe(1);
  });
});
