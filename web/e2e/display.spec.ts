// Blackboard or whiteboard: what the device says, what the member chose, and keeping that.
import { expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { test } from "./signed-in.ts";

const blackboard = "rgb(34, 42, 40)";
const whiteboard = "rgb(255, 255, 255)";
const toWhiteboard = "Switch to whiteboard";
const toBlackboard = "Switch to blackboard";

const button = (page: Page) => page.getByRole("button", { name: /^Switch to / });
/** A choice of the display: the language has a "Same as device" of its own. */
const radio = (page: Page, name: string) =>
  page.getByRole("group", { name: /^(Appearance|Apparence)$/ }).getByRole("radio", {
    name,
    exact: true,
  });
const heading = (page: Page) => page.getByRole("heading", { level: 1 });

/** The colour of the browser's own bar, written as the page's colours are. */
function bar(page: Page) {
  return page.evaluate(() => {
    const metas = document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]');
    const probe = document.documentElement.appendChild(document.createElement("span"));
    probe.style.color = metas.length === 1 ? (metas[0]?.content ?? "") : "";
    const colour = probe.style.color === "" ? "none" : getComputedStyle(probe).color;
    probe.remove();
    return colour;
  });
}

/** The page is on this board, and so is the browser's own bar. */
async function expectBoard(page: Page, board: string) {
  await expect(page.locator("body")).toHaveCSS("background-color", board);
  await expect.poll(() => bar(page)).toBe(board);
}

test.describe("on a dark device", () => {
  test.use({ colorScheme: "dark" });

  test("a first visit follows the device, also when it changes", async ({ page }) => {
    await page.goto("/household");
    await expectBoard(page, blackboard);
    await expect(button(page)).toHaveAccessibleName(toWhiteboard);
    await expect(radio(page, "Same as device")).toBeChecked();

    await page.emulateMedia({ colorScheme: "light" });
    await expectBoard(page, whiteboard);
    await expect(button(page)).toHaveAccessibleName(toBlackboard);
    await expect(radio(page, "Same as device")).toBeChecked();
    await expect(page.locator("html")).not.toHaveAttribute("data-display");
  });

  test("one tap switches from every main screen", async ({ page }) => {
    for (const { path } of screenList) {
      await page.goto(path);
      const shown = await page.locator("body").evaluate((b) => getComputedStyle(b).backgroundColor);
      await button(page).click();
      await expectBoard(page, shown === blackboard ? whiteboard : blackboard);
      await expect(button(page)).toHaveAccessibleName(
        shown === blackboard ? toBlackboard : toWhiteboard,
      );
      await button(page).click();
      await expectBoard(page, shown);
    }
  });

  test("the choice survives reopening, whatever the device says", async ({ page }) => {
    await page.goto("/");
    await button(page).click();
    await page.reload();
    await expectBoard(page, whiteboard);
    await expect(button(page)).toHaveAccessibleName(toBlackboard);
    await page.emulateMedia({ colorScheme: "light" });
    await page.emulateMedia({ colorScheme: "dark" });
    await expectBoard(page, whiteboard);
    await page.goto("/household");
    await expect(radio(page, "Whiteboard")).toBeChecked();
  });

  test("Same as device gives the decision back", async ({ page }) => {
    await page.goto("/household");
    await radio(page, "Whiteboard").check();
    await expectBoard(page, whiteboard);
    await radio(page, "Same as device").check();
    await expectBoard(page, blackboard);
    await expect(page.locator("html")).not.toHaveAttribute("data-display");
    await page.reload();
    await expect(radio(page, "Same as device")).toBeChecked();
    await page.emulateMedia({ colorScheme: "light" });
    await expectBoard(page, whiteboard);
  });

  test("the first paint already has the chosen display", async ({ page }) => {
    await page.addInitScript(() => {
      localStorage.setItem("ritournelle.display", "light");
      // What the root says when there is first something to paint.
      new MutationObserver((_, observer) => {
        if (document.body) {
          document.body.dataset.first = document.documentElement.dataset.display ?? "none";
          observer.disconnect();
        }
      }).observe(document, { childList: true, subtree: true });
    });
    let blocked = 0;
    await page.route("**/assets/**/*.js", (route) => {
      blocked += 1;
      return route.abort();
    });
    await page.goto("/");
    await expect(page.locator("body")).toHaveAttribute("data-first", "light");
    await expectBoard(page, whiteboard);
    expect(blocked).toBeGreaterThan(0);
    await expect(heading(page)).toHaveCount(0);
  });

  test("a value that is neither board counts as no choice", async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem("ritournelle.display", "pink"));
    await page.goto("/household");
    await expectBoard(page, blackboard);
    await expect(radio(page, "Same as device")).toBeChecked();
    await expect(page.locator("html")).not.toHaveAttribute("data-display");
  });
});

// `display.js` cannot read the style file before it has loaded, so it has the two colours too.
for (const [scheme, board] of [
  ["dark", blackboard],
  ["light", whiteboard],
] as const) {
  test(`the browser's bar has the board's colour before the styles load, ${scheme}`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.route("**/assets/**", (route) => route.abort());
    await page.goto("/");
    await expect.poll(() => bar(page)).toBe(board);
  });
}

for (const [refused, refuse] of [
  [
    "any use of storage",
    () =>
      Object.defineProperty(window, "localStorage", {
        get() {
          throw new DOMException("Refused.", "SecurityError");
        },
      }),
  ],
  [
    "writing to storage",
    () => {
      Storage.prototype.setItem = () => {
        throw new DOMException("Full.", "QuotaExceededError");
      };
    },
  ],
] as const) {
  test(`the app works when the browser refuses ${refused}`, async ({ page }) => {
    const errors: Error[] = [];
    page.on("pageerror", (error) => errors.push(error));
    await page.emulateMedia({ colorScheme: "dark" });
    await page.addInitScript(refuse);
    await page.goto("/");
    await button(page).click();
    await expectBoard(page, whiteboard);
    // Every area, without loading the page again.
    for (const name of ["Calendar", "History", "Chores", "Household"]) {
      await page.getByRole("navigation").getByRole("link", { name }).click();
      await expect(heading(page)).toHaveText(name);
      await expectBoard(page, whiteboard);
    }
    await expect(radio(page, "Whiteboard")).toBeChecked();
    await radio(page, "Blackboard").check();
    await expectBoard(page, blackboard);
    await radio(page, "Whiteboard").check();
    // It lasts only until the page closes.
    await page.reload();
    await expectBoard(page, blackboard);
    expect(errors).toEqual([]);
  });
}

test("two open tabs agree", async ({ page, context }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  const other = await context.newPage();
  await other.emulateMedia({ colorScheme: "dark" });
  await other.goto("/household");
  await expectBoard(other, blackboard);

  await button(page).click();
  await expectBoard(other, whiteboard);
  await expect(radio(other, "Whiteboard")).toBeChecked();
  await expect(button(other)).toHaveAccessibleName(toBlackboard);

  await radio(other, "Same as device").check();
  await expectBoard(page, blackboard);
  await expect(button(page)).toHaveAccessibleName(toWhiteboard);
});

test("storage emptied in another tab gives the decision back to the device", async ({
  page,
  context,
}) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/household");
  await button(page).click();
  await expectBoard(page, whiteboard);
  const other = await context.newPage();
  await other.goto("/");
  await other.evaluate(() => localStorage.clear());
  await expectBoard(page, blackboard);
  await expect(radio(page, "Same as device")).toBeChecked();
});

test("a later choice in another tab wins over one that storage refused here", async ({
  page,
  context,
}) => {
  await page.addInitScript(() => {
    Storage.prototype.setItem = () => {
      throw new DOMException("Full.", "QuotaExceededError");
    };
  });
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/household");
  await button(page).click();
  await expectBoard(page, whiteboard);
  const other = await context.newPage();
  await other.emulateMedia({ colorScheme: "light" });
  await other.goto("/");
  await button(other).click();
  await expectBoard(page, blackboard);
  await expect(radio(page, "Blackboard")).toBeChecked();
});

for (const width of [360, 1280]) {
  test(`the switch is an outlined picture with a name, ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/");
    const box = await button(page).boundingBox();
    expect(box).toMatchObject({ width: 44, height: 44 });
    await expect(button(page)).toHaveCSS("border-top-width", "1px");
    await expect(button(page)).toHaveCSS("border-top-style", "solid");
    await expect(button(page)).toHaveText("");
    // Its words, for those who point at it.
    await expect(button(page)).toHaveAttribute("title", toBlackboard);
    const sign = button(page).locator("svg");
    await expect(sign).toHaveAttribute("aria-hidden", "true");
    expect(await sign.boundingBox()).toMatchObject({ width: 20, height: 20 });
  });
}

/** The boxes of the name, the switch, the navigation and the screen's heading. */
async function boxes(page: Page) {
  const [name, toggle, navigation, title] = await Promise.all(
    [
      page.getByRole("banner").getByRole("link"),
      button(page),
      page.getByRole("navigation"),
      heading(page),
    ].map(async (part) => {
      const box = await part.boundingBox();
      if (box === null) {
        throw new Error("A part of the page is not shown.");
      }
      return { ...box, end: box.x + box.width, bottom: box.y + box.height };
    }),
  );
  return { name, toggle, navigation, title } as Record<
    "name" | "toggle" | "navigation" | "title",
    { x: number; y: number; end: number; bottom: number; height: number }
  >;
}

const areaNames = ["Today", "Calendar", "History", "Chores", "Household"];
const theSwitch = toWhiteboard;

for (const [device, width, order, inBanner] of [
  ["phone", 360, ["Ritournelle", theSwitch, ...areaNames, "Same as device"], 1],
  ["computer", 1280, ["Ritournelle", ...areaNames, theSwitch, "Same as device"], 0],
] as const) {
  test(`on a ${device} there is one switch, and Tab reaches it where it is seen`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/household");
    await expect(button(page)).toHaveCount(1);
    await expect(page.getByRole("banner").getByRole("button")).toHaveCount(inBanner);
    for (const name of order) {
      await page.keyboard.press("Tab");
      await expect(page.locator(":focus"), name).toHaveAccessibleName(name);
    }
  });
}

test("on a computer the switch comes after the navigation", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  const { toggle, navigation, title } = await boxes(page);
  expect(toggle.x).toBeGreaterThanOrEqual(navigation.end);
  expect(toggle.y).toBeLessThan(navigation.bottom);
  expect(toggle.bottom).toBeLessThanOrEqual(title.y);
});

for (const [width, textSize] of [
  [320, "100%"],
  [360, "200%"],
  [320, "200%"],
] as const) {
  test(`on a phone the switch ends the line of the name, ${width} px, ${textSize}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/");
    await page.evaluate(async (size) => {
      document.documentElement.style.fontSize = size;
      await document.fonts.ready;
    }, textSize);
    const { name, toggle, title } = await boxes(page);
    expect(name.end).toBeLessThanOrEqual(toggle.x);
    expect(toggle.end).toBeGreaterThan(width - 30);
    expect(toggle.y).toBeLessThan(name.bottom);
    expect(toggle.bottom).toBeGreaterThan(name.y);
    expect(toggle.bottom).toBeLessThanOrEqual(title.y);
  });
}

for (const [locale, section, choices, names] of [
  [
    "en-US",
    "Appearance",
    ["Blackboard", "Whiteboard", "Same as device"],
    [toWhiteboard, toBlackboard],
  ],
  [
    "fr-FR",
    "Apparence",
    ["Tableau noir", "Tableau blanc", "Comme l’appareil"],
    ["Passer au tableau blanc", "Passer au tableau noir"],
  ],
] as const) {
  test.describe(`in ${locale}`, () => {
    test.use({ locale, colorScheme: "dark", viewport: { width: 360, height: 800 } });

    test("Household has the three choices under Appearance", async ({ page }) => {
      await page.goto("/household");
      const group = page.getByRole("group", { name: section });
      await expect(group.getByRole("heading", { level: 2 })).toHaveText(section);
      await expect(group.getByRole("radio")).toHaveCount(choices.length);
      for (const choice of choices) {
        const label = group.locator("label", { hasText: choice });
        await expect(label.getByRole("radio", { name: choice })).toHaveCount(1);
        expect((await label.boundingBox())?.height, choice).toBeGreaterThanOrEqual(44);
      }
      // The whole of the label is the target, not the circle alone.
      const label = group.locator("label", { hasText: choices[1] });
      const size = await label.boundingBox();
      await label.click({ position: { x: (size?.width ?? 0) - 3, y: (size?.height ?? 0) / 2 } });
      await expect(radio(page, choices[1])).toBeChecked();
      await expectBoard(page, whiteboard);
      await expect(page.getByRole("button", { name: names[1] })).toBeVisible();
      // With the keyboard.
      await page.keyboard.press("ArrowLeft");
      await expect(radio(page, choices[0])).toBeChecked();
      await expectBoard(page, blackboard);
      await expect(page.getByRole("button", { name: names[0] })).toBeVisible();
    });
  });
}
