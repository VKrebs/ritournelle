// Moving between the areas, with a finger, a mouse or a keyboard.
import { expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { coveredAreas } from "./lists.ts";
import { test } from "./signed-in.ts";

const areas = [
  { path: "/", en: "Today", fr: "Aujourd’hui" },
  { path: "/calendar", en: "Calendar", fr: "Calendrier" },
  { path: "/history", en: "History", fr: "Historique" },
  { path: "/chores", en: "Chores", fr: "Tâches" },
  { path: "/household", en: "Household", fr: "Foyer" },
] as const;

const phone = { width: 360, height: 800 };
const computer = { width: 1280, height: 800 };

const link = (page: Page, name: string) =>
  page.getByRole("navigation").getByRole("link", { name, exact: true });
const heading = (page: Page) => page.getByRole("heading", { level: 1 });

async function expectArea(page: Page, area: (typeof areas)[number]) {
  await expect(heading(page)).toHaveText(area.en);
  await expect(page).toHaveURL(new RegExp(`:\\d+${area.path}$`));
  await expect(page).toHaveTitle(area.path === "/" ? "Ritournelle" : `${area.en} – Ritournelle`);
  await expect(page.locator("[aria-current]")).toHaveCount(1);
  await expect(link(page, area.en)).toHaveAttribute("aria-current", "page");
}

for (const viewport of [phone, computer]) {
  test(`each area opens in one tap and is marked as the current one, ${viewport.width} px`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto("/");
    await expect(page.getByRole("navigation").getByRole("link")).toHaveText(
      areas.map((area) => area.en),
    );
    // A tour of the five, and back to the first.
    for (const area of [...areas.slice(1), areas[0]]) {
      await link(page, area.en).click();
      await expectArea(page, area);
    }
    // Not by colour alone.
    const looks = await page
      .getByRole("navigation")
      .getByRole("link")
      .evaluateAll((links) =>
        links.map((element) => {
          const style = getComputedStyle(element);
          return [element.hasAttribute("aria-current"), style.fontWeight, style.textDecorationLine];
        }),
      );
    for (const [current, weight, line] of looks) {
      expect([weight, line]).toEqual(current ? ["600", "underline"] : ["400", "none"]);
    }
  });
}

test("each area says that it has nothing yet", async ({ page }) => {
  for (const [path, words] of [
    ["/", "No chores yet."],
    ["/calendar", "Nothing planned yet."],
    ["/history", "Nothing done yet."],
    ["/chores", "No chores yet."],
  ] as const) {
    await page.goto(path);
    await expect(page.getByRole("main")).toContainText(words);
  }
});

test("an area opens from its address, and Back returns to the one before", async ({ page }) => {
  const [, calendar, history, chores] = areas;
  await page.goto(history.path);
  await expectArea(page, history);
  // Nothing takes the focus when the app opens.
  await expect(page.locator("body")).toBeFocused();
  await link(page, chores.en).click();
  await expect(heading(page)).toBeFocused();
  await link(page, calendar.en).click();

  await page.goBack();
  await expectArea(page, chores);
  await expect(heading(page)).toBeFocused();
  await page.goBack();
  await expectArea(page, history);
  await expect(heading(page)).toBeFocused();
  await page.goForward();
  await expectArea(page, chores);
  await expect(heading(page)).toBeFocused();
});

test("choosing the current area again adds nothing to the history", async ({ page }) => {
  await page.goto("/");
  await link(page, "Calendar").click();
  const before = await page.evaluate(() => history.length);
  await link(page, "Calendar").click();
  await expect(heading(page)).toHaveText("Calendar");
  expect(await page.evaluate(() => history.length)).toBe(before);
});

test("a new area starts at its top, and Back returns to the place left", async ({ page }) => {
  await page.setViewportSize(phone);
  await page.goto("/");
  // No screen is long enough to scroll yet. Only Today is made so, to return to from a short one.
  await page.evaluate(() => {
    const tall = new CSSStyleSheet();
    tall.replaceSync('body:has(a[href="/"][aria-current="page"]) main { min-height: 3000px; }');
    document.adoptedStyleSheets = [tall];
    scrollTo(0, 500);
  });
  // A tap scrolls nothing; a click of the harness would, to lift the link clear of the padding.
  await link(page, "Calendar").dispatchEvent("click");
  await expect(heading(page)).toHaveText("Calendar");
  expect(await page.evaluate(() => scrollY)).toBe(0);
  expect(await page.evaluate(() => document.documentElement.scrollHeight)).toBe(phone.height);
  await page.goBack();
  await expect(heading(page)).toHaveText("Today");
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(500);
});

test("choosing the current area again goes to its top", async ({ page }) => {
  await page.setViewportSize(phone);
  await page.goto("/calendar");
  // No screen is long enough to scroll yet.
  await page.evaluate(() => {
    const main = document.querySelector("main") as HTMLElement;
    main.style.minHeight = "3000px";
    scrollTo(0, 500);
  });
  const before = await page.evaluate(() => history.length);
  // A tap scrolls nothing; a click of the harness would, to lift the link clear of the padding.
  await link(page, "Calendar").dispatchEvent("click");
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  expect(await page.evaluate(() => history.length)).toBe(before);
});

test("one slash at the end of an address is ignored", async ({ page }) => {
  await page.goto("/calendar/");
  await expect(heading(page)).toHaveText("Calendar");
  await expect(link(page, "Calendar")).toHaveAttribute("aria-current", "page");
  // It is the area that one is in, so choosing it adds nothing to the history.
  const before = await page.evaluate(() => history.length);
  await link(page, "Calendar").click();
  expect(await page.evaluate(() => history.length)).toBe(before);
  await page.goto("/calendar//");
  await expect(heading(page)).toHaveText("This page does not exist.");
});

test("the name of the product leads to Today", async ({ page }) => {
  await page.goto("/chores");
  await page.getByRole("banner").getByRole("link", { name: "Ritournelle" }).click();
  await expectArea(page, areas[0]);
});

test("the areas work with only a keyboard", async ({ page }) => {
  await page.goto("/");
  await expect(heading(page)).toBeVisible();
  const focused = page.locator(":focus");
  const outline = () =>
    focused.evaluate((element) => {
      const style = getComputedStyle(element);
      return { style: style.outlineStyle, width: style.outlineWidth, color: style.outlineColor };
    });
  const unseen = "rgba(0, 0, 0, 0)";

  await page.keyboard.press("Tab");
  await expect(focused).toHaveText("Ritournelle");
  for (const area of areas) {
    await page.keyboard.press("Tab");
    await expect(focused).toHaveText(area.en);
    const seen = await outline();
    expect(seen).toMatchObject({ style: "solid", width: "2px" });
    expect(seen.color).not.toBe(unseen);
  }
  // Back to Calendar.
  for (let step = 0; step < 3; step += 1) {
    await page.keyboard.press("Shift+Tab");
  }
  await page.keyboard.press("Enter");
  await expectArea(page, areas[1]);
  await expect(heading(page)).toBeFocused();
  // It is there for a screen reader to say, not to be acted on.
  expect((await outline()).color).toBe(unseen);
});

test("a link opens in a new tab when asked", async ({ page, context }) => {
  await page.goto("/");
  const calendar = link(page, "Calendar");
  for (const click of [
    () => calendar.click({ modifiers: ["ControlOrMeta"] }),
    () => calendar.click({ modifiers: ["Shift"] }),
    () => calendar.click({ button: "middle" }),
    async () => {
      await calendar.evaluate((element) => element.setAttribute("target", "_blank"));
      await calendar.click();
    },
  ]) {
    const [other] = await Promise.all([context.waitForEvent("page", { timeout: 5000 }), click()]);
    await expect(other).toHaveURL(/\/calendar$/);
    await other.close();
    await expect(heading(page)).toHaveText("Today");
    await expect(page).toHaveURL(/:\d+\/$/);
  }
});

for (const [locale, sentence, today, calendar] of [
  ["en-US", "This page does not exist.", "Today", "Calendar"],
  ["fr-FR", "Cette page n’existe pas.", "Aujourd’hui", "Calendrier"],
] as const) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale });

    test("an address that does not exist says so", async ({ page }) => {
      await page.goto("/nowhere");
      await expect(heading(page)).toHaveText(sentence);
      await expect(page).toHaveTitle(`${sentence} – Ritournelle`);
      await expect(page.locator("[aria-current]")).toHaveCount(0);
      await link(page, calendar).click();
      await expect(heading(page)).toHaveText(calendar);
      await page.goBack();
      await page.getByRole("main").getByRole("link", { name: today }).click();
      await expect(heading(page)).toHaveText(today);
    });
  });
}

test("the navigation is beside the name on a computer, and at the bottom of a phone", async ({
  page,
}) => {
  const boxes = async () => {
    const name = await page.getByRole("banner").getByRole("link").boundingBox();
    const navigation = await page.getByRole("navigation").boundingBox();
    const title = await heading(page).boundingBox();
    if (name === null || navigation === null || title === null) {
      throw new Error("A part of the page is not shown.");
    }
    return { name, navigation, title };
  };
  await page.setViewportSize(computer);
  await page.goto("/");
  const wide = await boxes();
  expect(wide.navigation.x).toBeGreaterThan(wide.name.x + wide.name.width);
  expect(wide.navigation.y).toBeLessThan(wide.name.y + wide.name.height);
  expect(wide.navigation.y + wide.navigation.height).toBeLessThanOrEqual(wide.title.y);

  await page.setViewportSize(phone);
  const narrow = await boxes();
  expect(narrow.navigation.y + narrow.navigation.height).toBe(phone.height);
});

for (const [locale, language] of [
  ["en-US", "en"],
  ["fr-FR", "fr"],
] as const) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale, viewport: phone });

    test("the five areas are side by side on a phone", async ({ page }) => {
      for (const area of areas) {
        await page.goto(area.path);
        await expect(link(page, area[language])).toHaveAttribute("aria-current", "page");
        await page.evaluate(() => document.fonts.ready);
        const tops = await page
          .getByRole("navigation")
          .getByRole("link")
          .evaluateAll((links) => links.map((element) => element.getBoundingClientRect().top));
        expect(new Set(tops).size, area.path).toBe(1);
      }
    });
  });
}

test("a list of settings goes under the navigation, which keeps its taps", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto("/household");
  await page.locator("summary").click();
  // The country, and the four parts.
  await expect(page.getByRole("combobox")).toHaveCount(5);
  expect(await coveredAreas(page)).toEqual([]);
});

test("what the keyboard is on is not hidden behind the navigation", async ({ page }) => {
  await page.setViewportSize(phone);
  await page.goto("/nowhere");
  await expect(heading(page)).toBeVisible();
  // No screen is long enough yet: the link is moved to where the navigation covers it.
  const back = page.getByRole("main").getByRole("link");
  await back.evaluate((element) => {
    const main = element.closest("main") as HTMLElement;
    main.style.paddingBlockEnd = "1000px";
    element.style.marginBlockStart = `${innerHeight - element.getBoundingClientRect().bottom}px`;
  });
  // The name, the switch of the display, the areas, then the link.
  for (let step = 0; step < areas.length + 3; step += 1) {
    await page.keyboard.press("Tab");
  }
  await expect(back).toBeFocused();
  const box = await back.boundingBox();
  const navigation = await page.getByRole("navigation").boundingBox();
  expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(navigation?.y ?? 0);
});

test.describe("with text at 200% and the phone's own bar", () => {
  test.use({ locale: "fr-FR", viewport: { width: 320, height: 640 } });

  test("the room kept above the navigation is as high as it is", async ({ page }) => {
    const session = await page.context().newCDPSession(page);
    await session.send("Emulation.setSafeAreaInsetsOverride", { insets: { bottom: 34 } });
    await page.goto("/");
    await expect(heading(page)).toBeVisible();
    const { navigation, room } = await page.evaluate(async () => {
      document.documentElement.style.fontSize = "200%";
      await document.fonts.ready;
      return {
        navigation: document.querySelector("nav")?.getBoundingClientRect().height ?? 0,
        room: Number.parseFloat(getComputedStyle(document.documentElement).scrollPaddingBlockEnd),
      };
    });
    expect(navigation).toBeGreaterThan(160);
    expect(room).toBeGreaterThanOrEqual(navigation);
  });
});

const paths = [...screenList.map((screen) => screen.path), "/nowhere"];

/** What sticks out of the screen, is broken or is covered. */
function faults(page: Page) {
  return page.evaluate(() => {
    const found: string[] = [];
    const width = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth > width) {
      found.push("the page scrolls sideways");
    }
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const range = document.createRange();
      range.selectNodeContents(node);
      const lines = [...range.getClientRects()];
      if (lines.some((line) => line.left < 0 || line.right > width)) {
        found.push(`cut off: ${node.textContent}`);
      }
      if (node.parentElement?.closest("nav") && lines.length > 1) {
        found.push(`broken: ${node.textContent}`);
      }
    }
    // At its end, the content is above the navigation of a phone.
    scrollTo(0, document.documentElement.scrollHeight);
    const navigation = document.querySelector("nav")?.getBoundingClientRect();
    const main = document.querySelector("main")?.getBoundingClientRect();
    // The browser scrolls by whole pixels, so a part of one may be left.
    const covered = navigation && main ? main.bottom - navigation.top : 0;
    if (navigation && navigation.top > innerHeight / 2 && covered >= 1) {
      found.push("the content ends behind the navigation");
    }
    return found;
  });
}

for (const locale of ["en-US", "fr-FR"]) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale });

    // 360 px with text at 100% is in `longer.spec.ts`, with longer texts.
    for (const [width, textSize] of [
      [320, "100%"],
      [360, "200%"],
    ] as const) {
      test(`nothing is cut off or scrolls sideways, ${width} px, text at ${textSize}`, async ({
        page,
      }) => {
        // Low enough for the page to scroll, and as low as the navigation still sticks.
        await page.setViewportSize({ width, height: 400 });
        for (const path of paths) {
          await page.goto(path);
          await expect(heading(page)).toBeVisible();
          await page.evaluate(async (size) => {
            document.documentElement.style.fontSize = size;
            await document.fonts.ready;
          }, textSize);
          await expect(page.getByRole("navigation").getByRole("link")).toHaveCount(areas.length);
          expect(await faults(page), path).toEqual([]);
        }
      });
    }
  });
}

// A computer zoomed to 400% has a screen this low, on which a navigation that stays takes half.
for (const [height, position] of [
  [200, "static"],
  [256, "static"],
  [399, "static"],
  [400, "sticky"],
] as const) {
  test(`on a screen ${height} px high the navigation is ${position}`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height });
    await page.goto("/");
    await expect(heading(page)).toBeVisible();
    const navigation = page.getByRole("navigation");
    await expect(navigation).toHaveCSS("position", position);
    const room = await page.evaluate(
      () => getComputedStyle(document.documentElement).scrollPaddingBlockEnd,
    );
    // Nothing covers the end of the screen, so nothing is kept free there.
    expect(room).toBe(position === "static" ? "0px" : "200px");
    await page.evaluate(() => {
      const main = document.querySelector("main") as HTMLElement;
      main.style.minHeight = "3000px";
    });
    const box = await navigation.boundingBox();
    if (position === "static") {
      // At the end of the page, after the content.
      const main = await page.getByRole("main").boundingBox();
      expect(box?.y).toBeGreaterThanOrEqual((main?.y ?? 0) + (main?.height ?? 0));
    } else {
      expect((box?.y ?? 0) + (box?.height ?? 0)).toBe(height);
    }
  });
}

for (const viewport of [phone, computer]) {
  test(`room is left at the top for the phone's own bar, ${viewport.width} px`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto("/");
    const name = page.getByRole("banner").getByRole("link");
    const without = await name.boundingBox();
    const session = await page.context().newCDPSession(page);
    await session.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 47 } });
    await expect.poll(async () => (await name.boundingBox())?.y).toBeGreaterThanOrEqual(47);
    // Without such a bar, nothing changes.
    expect(without?.y).toBeLessThan(47);
  });
}

/** Everything that can be pressed or typed into, with its size. */
const targets = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll("a, button, input, select, textarea")]
      // The switch of the display is in two places, of which a width shows one.
      .filter((element) => element.checkVisibility())
      // A radio button and its label are one target.
      .map((element) =>
        element.matches('[type="radio"]') ? (element.closest("label") ?? element) : element,
      )
      // A link inside a sentence has the height of its line.
      .filter((element) => {
        const sentence = element.closest("p")?.textContent?.trim();
        return sentence === undefined || sentence === element.textContent?.trim();
      })
      .map((element) => {
        const { width, height } = element.getBoundingClientRect();
        return { text: element.textContent, width, height };
      }),
  );

const smallTargets = async (page: Page) =>
  (await targets(page)).filter(({ width, height }) => width < 44 || height < 44);

for (const viewport of [phone, computer]) {
  test(`touch targets measure at least 44 by 44 pixels, ${viewport.width} px`, async ({ page }) => {
    await page.setViewportSize(viewport);
    for (const path of paths) {
      await page.goto(path);
      await expect(heading(page)).toBeVisible();
      expect((await targets(page)).length, path).toBeGreaterThanOrEqual(areas.length + 1);
      expect(await smallTargets(page), path).toEqual([]);
    }
  });
}

test.describe("signed out", () => {
  test.use({ signedIn: false });

  for (const [locale, width, textSize] of [
    ["en-US", 320, "100%"],
    ["fr-FR", 320, "100%"],
    ["fr-FR", 360, "200%"],
  ] as const) {
    test.describe(`in ${locale}`, () => {
      test.use({ locale });

      test(`nothing is cut off or too small, ${width} px, text at ${textSize}`, async ({
        page,
      }) => {
        await page.setViewportSize({ width, height: 640 });
        for (const path of ["/", "/about", "/server-knows"]) {
          await page.goto(path);
          await expect(heading(page)).toBeVisible();
          await page.evaluate(async (size) => {
            document.documentElement.style.fontSize = size;
            await document.fonts.ready;
          }, textSize);
          expect(await faults(page), path).toEqual([]);
          expect(await smallTargets(page), path).toEqual([]);
        }
      });
    });
  }
});
