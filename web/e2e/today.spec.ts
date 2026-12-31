import { expect, type Page } from "@playwright/test";
import { answerInstead } from "./fake-keeper.ts";
import { test } from "./signed-in.ts";

// The clocks change there on 29 March and 25 October 2026, and its day starts before the one in UTC.
test.use({ locale: "en-GB", timezoneId: "Europe/Paris" });

const header = (page: Page) => page.getByRole("banner");
const date = (page: Page) => header(page).locator("time");

/** Opens a screen with the clock standing at this moment. */
async function openAt(page: Page, moment: string, path = "/") {
  const at = new Date(moment).getTime();
  await page.clock.install({ time: at - 60_000 });
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.clock.pauseAt(at);
}

async function expectDay(page: Page, words: string, day: string) {
  await expect(date(page)).toHaveText(words);
  await expect(date(page)).toHaveAttribute("datetime", day);
}

test.describe("in the United States", () => {
  test.use({ locale: "en-US" });

  test("the header says which day it is, in the language and format chosen", async ({ page }) => {
    await openAt(page, "2026-12-28T00:30:00+01:00", "/household");
    await expectDay(page, "Monday, December 28", "2026-12-28");
    await page.getByRole("combobox", { name: "Country" }).selectOption("GB");
    await expectDay(page, "Monday 28 December", "2026-12-28");
    await page.getByRole("radio", { name: "Français" }).check();
    // French starts a day's name with a small letter, but not where it stands alone.
    await expectDay(page, "Lundi 28 décembre", "2026-12-28");
    await expect(page).toHaveTitle("Foyer – Ritournelle");
    // A screen reader is not interrupted when the day changes.
    expect(
      await date(page).evaluate((time) =>
        time.closest("[aria-live], [role=status], [role=alert], [role=log], [role=timer]"),
      ),
    ).toBeNull();
  });
});

test("the date changes at midnight, also when the clocks change", async ({ page }) => {
  const example = page.getByText(/Weeks start on/);
  await openAt(page, "2026-03-28T23:59:00+01:00", "/household");
  await expectDay(page, "Saturday 28 March", "2026-03-28");

  // A timer may come a little early: here, a minute before midnight.
  await page.clock.setSystemTime(new Date("2026-03-28T23:58:00+01:00"));
  await page.clock.fastForward("01:00");
  await expectDay(page, "Saturday 28 March", "2026-03-28");
  await page.clock.fastForward("01:00");
  await expectDay(page, "Sunday 29 March", "2026-03-29");
  await expect(example).toContainText("Sunday 29 March, 29/03/2026");
  // A day of 23 hours.
  await page.clock.fastForward("23:00:00");
  await expectDay(page, "Monday 30 March", "2026-03-30");

  await page.clock.setSystemTime(new Date("2026-10-24T23:59:20+02:00"));
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  // At midnight itself, not up to a minute after it.
  await page.clock.fastForward("00:40");
  await expectDay(page, "Sunday 25 October", "2026-10-25");
  // A day of 25 hours.
  await page.clock.fastForward("24:00:00");
  await expectDay(page, "Sunday 25 October", "2026-10-25");
  await page.clock.fastForward("01:00:00");
  await expectDay(page, "Monday 26 October", "2026-10-26");
});

test("the date is right when the page comes back after a night", async ({ page }) => {
  await openAt(page, "2026-12-28T18:00:00+01:00");
  await expectDay(page, "Monday 28 December", "2026-12-28");
  await expect(page).toHaveTitle("Ritournelle");

  // The timers of a sleeping device stand still: only the clock has moved on.
  const wake = async (morning: string, event: string) => {
    await page.clock.setSystemTime(new Date(`${morning}T07:00:00+01:00`));
    await page.evaluate((event) => {
      const target = event === "visibilitychange" ? document : window;
      target.dispatchEvent(new Event(event));
    }, event);
  };
  await wake("2026-12-29", "visibilitychange");
  await expectDay(page, "Tuesday 29 December", "2026-12-29");
  await wake("2026-12-30", "focus");
  await expectDay(page, "Wednesday 30 December", "2026-12-30");
  await wake("2026-12-31", "pageshow");
  await expectDay(page, "Thursday 31 December", "2026-12-31");
});

test("the date is right within a minute when the page never went away", async ({ page }) => {
  await openAt(page, "2026-12-28T18:00:00+01:00");
  await expectDay(page, "Monday 28 December", "2026-12-28");
  // A laptop slept with the app in front, so the page hears nothing when it wakes.
  await page.clock.setSystemTime(new Date("2026-12-29T07:00:00+01:00"));
  await page.clock.fastForward("01:00");
  await expectDay(page, "Tuesday 29 December", "2026-12-29");
});

test.describe("on a journey", () => {
  // The test sets the zone itself, which it can do only where Playwright did not.
  test.use({ timezoneId: undefined });

  test("until the household is open, the date follows the device, also a whole day away", async ({
    page,
  }) => {
    // Then it is that of the household: `sign-in.spec.ts`.
    await answerInstead(page, { state: "signedIn" });
    const session = await page.context().newCDPSession(page);
    const travel = async (timezoneId: string) => {
      await session.send("Emulation.setTimezoneOverride", { timezoneId });
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    };
    await openAt(page, "2026-12-28T12:00:00Z", "/household");
    await travel("Pacific/Kiritimati");
    await expectDay(page, "Tuesday 29 December", "2026-12-29");
    // The example's time is not a moment of the zone left behind: in the text and in the list.
    await expect(page.getByText(/Weeks start on/)).toContainText("14:30");
    await expect(page.getByRole("main").locator("details")).toContainText(
      "14:30 (same as country)",
    );
    // The same day, which started later here: right also when the date is written again.
    await travel("Pacific/Auckland");
    await page.getByRole("radio", { name: "Français" }).check();
    await expectDay(page, "Mardi 29 décembre", "2026-12-29");
    // Midnight of the 28th in Honolulu is the same moment as midnight of the 29th in Kiritimati.
    await travel("Pacific/Kiritimati");
    await travel("Pacific/Honolulu");
    await expectDay(page, "Lundi 28 décembre", "2026-12-28");
  });
});

/** Where something is on the screen. */
async function box(page: Page, what: "name" | "date" | "switch" | "title" | "areas") {
  const found = await {
    name: header(page).getByRole("link", { name: "Ritournelle" }),
    date: date(page),
    switch: page.getByRole("button", { name: /blackboard|whiteboard|tableau/ }),
    title: page.getByRole("heading", { level: 1 }),
    areas: page.getByRole("navigation"),
  }[what].boundingBox();
  if (found === null) {
    throw new Error(`The ${what} is not on the screen.`);
  }
  return { ...found, end: found.x + found.width, bottom: found.y + found.height };
}

test("the date stands beside the name where there is room, else under it", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openAt(page, "2026-09-30T12:00:00+02:00");
  const name = await box(page, "name");
  const beside = await box(page, "date");
  expect(beside.x).toBeGreaterThan(name.end);
  expect(beside.y).toBeLessThan(name.bottom);

  await page.setViewportSize({ width: 800, height: 800 });
  const above = await box(page, "name");
  const under = await box(page, "date");
  expect(under.x).toBe(above.x);
  expect(under.y).toBeGreaterThan(above.y + above.height / 2);
  // It is the date that gives way, not the areas.
  expect((await box(page, "areas")).y).toBeLessThan(above.bottom);
});

test.describe("in French, on the narrowest phone", () => {
  test.use({ locale: "fr-FR", viewport: { width: 320, height: 700 } });

  test("the longest date leaves room for the switch", async ({ page }) => {
    await openAt(page, "2026-09-30T12:00:00+02:00");
    await expect(date(page)).toHaveText("Mercredi 30 septembre");
    const name = await box(page, "name");
    const long = await box(page, "date");
    const toggle = await box(page, "switch");
    const title = await box(page, "title");
    expect(long.y).toBeGreaterThan(name.y + name.height / 2);
    // One line.
    expect(long.height).toBeLessThan(30);
    // The switch is at the end of the name's line.
    expect(toggle.x).toBeGreaterThan(name.end);
    expect(toggle.y).toBeLessThan(name.bottom);
    expect(toggle.bottom).toBeLessThanOrEqual(long.y);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);

    await page.clock.setSystemTime(new Date("2026-05-02T12:00:00+02:00"));
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(date(page)).toHaveText("Samedi 2 mai");
    expect(await box(page, "switch")).toEqual(toggle);
    expect(await box(page, "title")).toEqual(title);

    // The narrowest computer: the areas leave the date too little room, so they give way, and it
    // is not broken in two.
    await page.clock.setSystemTime(new Date("2026-09-30T12:00:00+02:00"));
    await page.setViewportSize({ width: 720, height: 700 });
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(date(page)).toHaveText("Mercredi 30 septembre");
    expect((await box(page, "date")).height).toBeLessThan(30);
  });
});
