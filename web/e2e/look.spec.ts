// The look of every screen, on both displays, in both languages, on a phone and a computer.
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { test } from "./signed-in.ts";

const hand = "Caveat Variable";
const plain = "Inter Variable";

/** Every text on the page that can be seen, with the look it has. */
function visibleTexts(page: Page) {
  return page.evaluate(() => {
    const elements = new Set<Element>(document.querySelectorAll("input, select, textarea"));
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      if (node.textContent?.trim() && node.parentElement !== null) {
        elements.add(node.parentElement);
      }
    }
    return [...elements]
      .filter((element) => element.checkVisibility({ visibilityProperty: true }))
      .map((element) => {
        const style = getComputedStyle(element);
        return {
          text: element.textContent?.trim() || element.tagName,
          size: style.fontSize,
          typeface: (style.fontFamily.split(",")[0] ?? "").replaceAll('"', ""),
          weight: style.fontWeight,
          mayBeHandwritten:
            element.closest("h1, h2, [data-member]") !== null ||
            // The one exception: the name of the product, and nothing else under its mark.
            element.closest("[data-product-name]")?.textContent === "Ritournelle",
        };
      });
  });
}

/** How well one colour can be read on another, from 1 to 21, as WCAG counts it. */
function contrast(one: number[], other: number[]): number {
  const [lighter, darker] = [luminance(one), luminance(other)].sort((a, b) => b - a) as [
    number,
    number,
  ];
  return (lighter + 0.05) / (darker + 0.05);
}

function luminance(colour: number[]): number {
  const [red, green, blue] = colour.map((value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

/** The colours that these variables of the page give, and the one the page is drawn on. */
function colours(page: Page, names: string[]) {
  return page.evaluate((names) => {
    const probe = document.body.appendChild(document.createElement("span"));
    const numbers = (colour: string) => (colour.match(/[\d.]+/g) ?? []).map(Number);
    const found = names.map((name) => {
      // Without this, a variable that is not there would pass with the colour of the page's text.
      if (getComputedStyle(probe).getPropertyValue(name) === "") {
        return { name, colour: undefined };
      }
      probe.style.color = `var(${name})`;
      return { name, colour: numbers(getComputedStyle(probe).color) };
    });
    probe.remove();
    return { found, background: numbers(getComputedStyle(document.body).backgroundColor) };
  }, names);
}

const displays = ["light", "dark"] as const;

/**
 * Runs one check of a page as a step of its test. Its expectations are soft, so that a failure
 * does not hide the other checks, and they take the step's name, so that the report says which
 * check it is.
 */
function check(name: string, body: (name: string) => Promise<void>) {
  return test.step(name, () => body(name));
}

/** Opens a screen, and waits for what the checks look at. */
async function open(page: Page, path: string) {
  // The header shows the date: the longest one, the same on every day that the checks run.
  await page.clock.setFixedTime(new Date("2026-09-30T12:00:00"));
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  // A typeface is asked for when a text is first laid out, so lay out before waiting for it.
  await page.evaluate(() => {
    document.body.getBoundingClientRect();
    return document.fonts.ready;
  });
}

/** What someone sees who is not signed in: the sign-in screen, and one of the open pages. */
const signedOut = ["/", "/about"].map((path) => ({ path, signedIn: false }));

// Every screen, and what an address without one shows. Each is opened once in a language; the display
// and the width change in place, which is much faster.
for (const { path, signedIn } of [
  ...[...screenList.map(({ path }) => path), "/nowhere"].map((path) => ({ path, signedIn: true })),
  ...signedOut,
]) {
  const who = signedIn ? "" : ", signed out";
  for (const [locale, language] of [
    ["en-US", "en"],
    ["fr-FR", "fr"],
  ] as const) {
    test.describe(`in ${locale}`, () => {
      test.use({ locale, signedIn });

      test(`the look of ${path}${who}, ${language}`, async ({ page, baseURL }) => {
        const fontHosts: string[] = [];
        page.on("request", (request) => {
          if (request.resourceType() === "font") {
            fontHosts.push(new URL(request.url()).host);
          }
        });
        await open(page, path);
        if (path === "/household") {
          await expect(page.locator("[data-member]")).toHaveText(["Léa"]);
        }
        for (const width of [360, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          for (const display of displays) {
            await page.emulateMedia({ colorScheme: display });
            const place = `${language}, ${display}, ${width} px`;
            const texts = await visibleTexts(page);

            await check(
              `every text uses the two typefaces, four sizes and their weights, ${place}`,
              async (name) => {
                // The largest size is smaller on phones.
                const sizes = [width < 720 ? "40px" : "48px", "30px", "18px", "15px"];
                expect.soft(texts.length, name).toBeGreaterThan(0);
                const wrong = texts.filter(
                  ({ size, typeface, weight }) =>
                    !sizes.includes(size) ||
                    !(
                      (typeface === plain && ["400", "600"].includes(weight)) ||
                      (typeface === hand && weight === "700")
                    ),
                );
                expect.soft(wrong, name).toEqual([]);
              },
            );

            await check(
              `Caveat appears only in headings, members' names and the product's name, ${place}`,
              async (name) => {
                const written = texts.filter(({ typeface }) => typeface === hand);
                // The screen's own heading at least, so that the check has something to look at.
                expect.soft(written.length, name).toBeGreaterThan(0);
                expect
                  .soft(
                    written.filter(({ mayBeHandwritten }) => !mayBeHandwritten),
                    name,
                  )
                  .toEqual([]);
              },
            );

            await check(
              `the typefaces come from this server and are really used, ${place}`,
              async (name) => {
                const loaded = await page.evaluate(async () => {
                  await document.fonts.ready;
                  return [...document.fonts]
                    .filter((font) => font.status === "loaded")
                    .map((font) => font.family.replaceAll('"', ""));
                });
                expect.soft(loaded, name).toContain(plain);
                expect.soft(loaded, name).toContain(hand);
                expect.soft([...new Set(fontHosts)], name).toEqual([new URL(baseURL ?? "").host]);
              },
            );

            // The slowest check. French has the same elements and colours, so once is enough there.
            if (language === "en" || (width === 360 && display === "light")) {
              await check(`the screen has no accessibility fault, ${place}`, async (name) => {
                // At the end of the page nothing is under the navigation of a phone, which stays: the
                // distance between the two would be that of a place, not of the look.
                await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
                const { violations } = await new AxeBuilder({ page })
                  .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
                  .analyze();
                expect.soft(violations, name).toEqual([]);
              });
            }
          }
        }
      });
    });
  }
}

// The two checks below look at the style sheet, not at a screen.
test("headings in Inter have more room than handwritten ones", async ({ page }) => {
  await open(page, "/");
  // No screen has a third-level heading yet, so one of each is put on the page.
  const room = await page.evaluate(() =>
    ["h1", "h2", "h3"].map((level) => {
      const heading = document.body.appendChild(document.createElement(level));
      const style = getComputedStyle(heading);
      const ratio = Number.parseFloat(style.lineHeight) / Number.parseFloat(style.fontSize);
      heading.remove();
      return Math.round(ratio * 100) / 100;
    }),
  );
  expect(room).toEqual([1.05, 1.05, 1.3]);
});

for (const display of displays) {
  test.describe(`on the ${display} display`, () => {
    test.use({ colorScheme: display });

    test(`every colour can be read on its board, ${display}`, async ({ page }) => {
      await open(page, "/");
      // Text needs 4.5 to 1, the outline of a control 3 to 1.
      const needed: Record<string, number> = {
        "--ink": 4.5,
        "--ink-soft": 4.5,
        "--late": 4.5,
        ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((member) => [`--name-${member}`, 4.5])),
        "--edge": 3,
      };
      const { found, background } = await colours(page, ["--board", ...Object.keys(needed)]);
      const [board, ...others] = found;
      expect(board?.colour?.[3] ?? 1, "--board is opaque").toBe(1);
      // The page is drawn on the board, and the board is the one of this display.
      expect(background).toEqual(board?.colour);
      expect(luminance(background) > 0.5).toBe(display === "light");
      const faint = others.flatMap(({ name, colour }) => {
        // What is behind shows through, so the ratio would not be the one that is seen.
        if ((colour?.[3] ?? 1) < 1) {
          return [`${name}: not opaque`];
        }
        const ratio = colour === undefined ? 0 : contrast(colour, background);
        return ratio >= (needed[name] ?? 0) ? [] : [`${name}: ${ratio.toFixed(2)} to 1`];
      });
      expect(faint).toEqual([]);
    });
  });
}
