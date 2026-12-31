// Every screen in a language whose texts are longer than the English ones, on a narrow phone:
// nothing is cut off, and every text that people see or hear came from a language file.
import { chromium, expect, type Page } from "@playwright/test";
import english from "../src/languages/en.json" with { type: "json" };
import { screenList } from "../src/screen-list.ts";
import { answerInstead } from "./fake-keeper.ts";
import { coveredAreas, cutChoices } from "./lists.ts";
import { longer } from "./longer.ts";
import { test } from "./signed-in.ts";

const phone = { width: 360, height: 800 };
const locale = "fr-FR";

test.use({ locale, viewport: phone });

/** Answers the page's request for the French texts with the longer ones. */
function speakLonger(page: Page) {
  return page.route(/\/fr-[^/]*\.js$/, (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: `export default ${JSON.stringify(longer(english))};`,
    }),
  );
}

/** Opens a screen in the longer language, and waits for what the checks look at. */
async function open(page: Page, path: string) {
  await speakLonger(page);
  // The header shows the date: the longest one, the same on every day that the checks run.
  await page.clock.setFixedTime(new Date("2026-09-30T12:00:00"));
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/^⟦.+⟧$/);
  // A typeface is asked for when a text is first laid out, so lay out before waiting for it.
  await page.evaluate(() => {
    document.body.getBoundingClientRect();
    return document.fonts.ready;
  });
}

/**
 * The texts that people see, or hear from a screen reader, that are not between the marks of the
 * longer language: written in the code, or put together there.
 */
function fromElsewhere(page: Page) {
  return page.evaluate(() => {
    const spoken = [
      "aria-label",
      "aria-description",
      "aria-roledescription",
      "aria-valuetext",
      "aria-placeholder",
      "alt",
      "title",
      "placeholder",
      "label",
    ];
    // No text to translate: the product's name, what people wrote, a code or a command, a date or a
    // time, and a language's own name.
    const excepted = "[data-product-name], [data-written], [translate=no], time, [lang]:not(html)";
    const found: string[] = [];
    let checked = 0;
    const check = (element: Element, text: string | null) => {
      // A list shows its choices when it is open.
      const shown = element.closest("select") ?? element;
      if (
        !text?.trim() ||
        !shown.checkVisibility({ visibilityProperty: true }) ||
        element.closest(excepted) ||
        // Every list begins with a text of the app. What follows are names of countries and
        // examples of formats.
        element.closest('option:not([value=""])')
      ) {
        return;
      }
      checked += 1;
      if (!/^⟦[^⟦⟧]*⟧$/.test(text.trim())) {
        found.push(text.trim());
      }
    };
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      check(node.parentElement as Element, node.textContent);
    }
    for (const element of document.body.querySelectorAll("*")) {
      for (const attribute of spoken) {
        check(element, element.getAttribute(attribute));
      }
    }
    // The tab has the screen's name, then the product's; the start page has the product's alone.
    if (document.title !== "Ritournelle" && !/^⟦[^⟦⟧]*⟧ – Ritournelle$/.test(document.title)) {
      found.push(`the tab: ${document.title}`);
    }
    return { checked, found };
  });
}

/** The texts that are cut off or covered, and the controls that cannot be reached. */
function faults(page: Page) {
  return page.evaluate(() => {
    const found: string[] = [];
    const width = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth > width) {
      found.push("the page scrolls sideways");
    }
    const sticksOut = (box: DOMRect) => box.left < -0.5 || box.right > width + 0.5;
    /** Whether something else lies over the middle of this box, once it is scrolled to. */
    const covered = (element: Element, box: () => DOMRect) => {
      // Away from the edges, where the navigation of a phone stays.
      element.scrollIntoView({ block: "center" });
      const { left, top, width, height } = box();
      return !element.contains(document.elementFromPoint(left + width / 2, top + height / 2));
    };
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const element = node.parentElement as Element;
      // The choices of a list are looked at below.
      if (
        !node.textContent?.trim() ||
        element.closest("select") ||
        !element.checkVisibility({ visibilityProperty: true })
      ) {
        continue;
      }
      const range = document.createRange();
      range.selectNodeContents(node);
      for (let around: Element | null = element; around; around = around.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(around);
        const hides = (overflow: string) => overflow === "hidden" || overflow === "clip";
        if (
          (hides(overflowX) && around.scrollWidth > around.clientWidth) ||
          (hides(overflowY) && around.scrollHeight > around.clientHeight)
        ) {
          found.push(`cut off by its box: ${node.textContent}`);
        }
      }
      if ([...range.getClientRects()].some(sticksOut)) {
        found.push(`outside the screen: ${node.textContent}`);
      }
      if (covered(element, () => range.getClientRects()[0] as DOMRect)) {
        found.push(`covered: ${node.textContent}`);
      }
    }
    const controls = [...document.querySelectorAll("a, button, input, select, textarea, summary")]
      // The switch of the display is in two places, of which a width shows one.
      .filter((element) => element.checkVisibility({ visibilityProperty: true }))
      // A radio button and its label are one target.
      .map((element) =>
        element.matches('[type="radio"]') ? (element.closest("label") ?? element) : element,
      );
    for (const control of controls) {
      const name = control.textContent || control.getAttribute("aria-label");
      const unreached = covered(control, () => control.getBoundingClientRect());
      const box = control.getBoundingClientRect();
      if (unreached || sticksOut(box)) {
        found.push(`cannot be reached: ${name}`);
      }
      if (box.width < 44 || box.height < 44) {
        found.push(`smaller than 44 by 44: ${name}`);
      }
    }
    scrollTo(0, 0);
    return found;
  });
}

/** Both checks of the page as it is, on both displays. */
async function expectRoom(page: Page) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await test.step(`room for longer texts, ${colorScheme}`, async () => {
      expect.soft(await faults(page), colorScheme).toEqual([]);
      expect.soft(await cutChoices(page), colorScheme).toEqual([]);
    });
    await test.step(`every visible text comes from the language files, ${colorScheme}`, async () => {
      const { checked, found } = await fromElsewhere(page);
      // The heading and the areas at least, so that the check has something to look at.
      expect.soft(checked, colorScheme).toBeGreaterThan(5);
      expect.soft(found, colorScheme).toEqual([]);
    });
  }
}

// Every screen, and what an address without one shows. Household has a test of its own.
const paths = [...screenList.map((screen) => screen.path), "/nowhere"];

for (const path of paths.filter((path) => path !== "/household")) {
  test(`longer texts have room on ${path}, and come from the language files`, async ({ page }) => {
    await open(page, path);
    await expectRoom(page);
  });
}

test("longer texts have room where the household does not open", async ({ page }) => {
  await answerInstead(page, { state: "signedIn", open: { failure: "out_of_step" } });
  await open(page, "/");
  await expect(page.getByRole("region")).toBeVisible();
  await expectRoom(page);
});

test.describe("signed out", () => {
  test.use({ signedIn: false });

  for (const path of ["/", ...screenList.filter((it) => "open" in it).map(({ path }) => path)]) {
    test(`longer texts have room on ${path}`, async ({ page }) => {
      await open(page, path);
      await expectRoom(page);
    });
  }

  for (const failure of ["wrong", "wait", "out_of_step", "not_loaded"] as const) {
    test(`longer texts have room beside a failure to sign in: ${failure}`, async ({ page }) => {
      await answerInstead(page, {
        state: "signedOut",
        signIn: {
          failure,
          seconds: 30,
          question:
            failure === "out_of_step" ? { missing: 1000, accept: new Uint8Array() } : undefined,
        },
      });
      await open(page, "/");
      await page.locator("summary").click();
      await page.locator("input").first().fill("léa");
      await page.locator("input").nth(1).fill(" x");
      await page.locator("form [type=submit]").click();
      // It says what came of it, under the field or under the button.
      const said = page.locator("form :is([aria-invalid] + *, p, [role=status])");
      await expect(said.filter({ hasText: /⟦/ }).first()).toBeVisible();
      await expect(page.locator("input").first()).toHaveJSProperty(
        "readOnly",
        failure === "out_of_step",
      );
      await expectRoom(page);
    });
  }

  test("longer texts have room where nobody knows who is here", async ({ page }) => {
    await answerInstead(page, { state: { failure: "unreachable" } });
    await open(page, "/");
    await expectRoom(page);
  });

  test("longer texts have room where the keys are left", async ({ page }) => {
    await answerInstead(page, { state: "signedIn", open: { failure: "not_deleted" } });
    await open(page, "/");
    await expect(page.locator("nav")).toHaveCount(0);
    await expectRoom(page);
  });

  test("longer texts have room in the steps of the first start", async ({ page }) => {
    test.setTimeout(60_000);
    const recoveryCode = "WWWW-MMMM-WWWW-MMMM-WWWW-MMMM-WWWW";
    await answerInstead(page, { state: "new", checkCode: null, prepare: { recoveryCode } });
    await open(page, "/");
    const field = (at: number) => page.locator("form input").nth(at);
    const send = () => page.locator("form [type=submit]").click();
    /** The step as it is, and then with something wrong. */
    const check = async () => {
      await expectRoom(page);
      await send();
      await expect(page.locator("[aria-invalid]")).toHaveCount(1);
      await expectRoom(page);
    };
    await check();
    await field(0).fill("0000-0000-0000-0000");
    await send();
    await expect(field(1)).toBeVisible();
    await check();
    await field(0).fill("Rue des Lilas");
    await field(1).fill("Léa");
    await send();
    await expect(page.locator("[autocomplete=new-password]").first()).toBeVisible();
    await check();
    await field(0).fill("léa");
    await field(1).fill("a good password for Léa");
    await field(2).fill("a good password for Léa");
    await send();
    await expect(page.locator("[data-recovery-code]")).toBeVisible();
    await check();
  });
});

test("longer texts have room on /household with every part open", async ({ page }) => {
  await open(page, "/household");
  await expect(page.locator("[data-member]")).toHaveText(["Léa"]);
  await page.locator("summary").click();
  // Something personal, so that the line that opens the part says how much is changed.
  // The country, one with a long short date, then its four parts in the order of the screen.
  const lists = page.locator("select");
  await lists.first().selectOption("HU");
  await lists.nth(2).selectOption("dmy-dots");
  await lists.nth(3).selectOption("12");
  await expect(page.locator("summary")).toContainText("(2");
  await expectRoom(page);
  await page.setViewportSize({ width: 360, height: 740 });
  expect.soft(await coveredAreas(page)).toEqual([]);
});

test("longer texts have room around the warning about HTTPS", async ({ baseURL }) => {
  // A name that is not this machine's, over plain HTTP, as in `notices.spec.ts`.
  const browser = await chromium.launch({
    executablePath: process.env.CHROME_PATH,
    args: ["--host-resolver-rules=MAP ritournelle.test 127.0.0.1", "--no-proxy-server"],
  });
  try {
    const page = await browser.newPage({
      baseURL: `http://ritournelle.test:${new URL(baseURL ?? "").port}`,
      locale,
      serviceWorkers: "block",
      viewport: phone,
    });
    await open(page, "/about");
    await expect(page.getByRole("region")).toBeVisible();
    await expectRoom(page);
    await page.goto("/");
    await expect(page.locator("form")).toHaveCount(0);
    await expectRoom(page);
  } finally {
    await browser.close();
  }
});

test("longer texts have room around the hint about installing", async ({ page }) => {
  // What Apple's browser says on an iPhone where the app was not added to the Home Screen.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "standalone", { get: () => false });
    Object.defineProperty(navigator, "maxTouchPoints", { get: () => 5 });
  });
  await open(page, "/");
  await expect(page.getByRole("region")).toBeVisible();
  await expectRoom(page);
});
