// Every screen in a language whose texts are longer than the English ones, on a narrow phone:
// nothing is cut off, and every text that people see or hear came from a language file.
import { chromium, expect, type Page, test } from "@playwright/test";
import english from "../src/languages/en.json" with { type: "json" };
import regions from "../src/regions.json" with { type: "json" };
import { screenList } from "../src/screen-list.ts";
import { longer } from "./longer.ts";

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
  if (path === "/about") {
    // The version arrives after the rest of the screen.
    await expect(page.getByTestId("core-version")).toHaveText(/\d/);
  }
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
    // No text to translate: the product's name, a date or a time, and a language's own name.
    const excepted = "[data-product-name], time, [lang]:not(html)";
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

/**
 * The choices that a closed list would cut off, each tried as the only one of its list.
 *
 * One may be cut off: the first of a list of formats, "Same as country: 28. 12. 2026.". With 40%
 * more it is wider than this phone, whatever the style of the list, and the opened list, which the
 * browser draws, shows it whole.
 */
function cutChoices(page: Page) {
  return page.evaluate(() =>
    [...document.querySelectorAll("select")].flatMap((list) =>
      [...list.options].flatMap((option) => {
        if (option.value === "" && list.closest("details")) {
          return [];
        }
        // A list that is left to take its own width is as wide as its choice needs.
        const trial = list.cloneNode() as HTMLSelectElement;
        trial.append(option.cloneNode(true));
        trial.style.width = "max-content";
        trial.style.maxWidth = "none";
        list.after(trial);
        const needed = trial.offsetWidth;
        trial.remove();
        return needed > list.offsetWidth ? [option.text] : [];
      }),
    ),
  );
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

test("longer texts have room on /household with every part open", async ({ page }) => {
  await open(page, "/household");
  await page.locator("summary").click();
  // Something personal, so that the line that opens the part says how much is changed.
  // The country, then its four parts in the order of the screen.
  const lists = page.locator("select");
  await lists.nth(2).selectOption("28.12.2026");
  await lists.nth(3).selectOption("12");
  await expect(page.locator("summary")).toContainText("(2");
  // The examples in the lists are those of the country, so every country is tried.
  const cut = new Set<string>();
  for (const region of Object.keys(regions)) {
    await lists.first().selectOption(region);
    for (const choice of await cutChoices(page)) {
      cut.add(`${region}: ${choice}`);
    }
  }
  expect.soft([...cut]).toEqual([]);
  await expectRoom(page);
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
    await open(page, "/");
    await expect(page.getByRole("region")).toBeVisible();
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
