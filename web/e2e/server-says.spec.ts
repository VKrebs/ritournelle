// What the app makes of what the server says of a household, or does not say.
import { expect, type Page } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import { answerInstead } from "./fake-keeper.ts";
import { lilas, test } from "./households.ts";
import { addMember, prepared } from "./keeper-tools.ts";
import {
  asksHousehold,
  fakes,
  fillIn,
  heading,
  home,
  leftBehind,
  long,
  lookAgain,
  openAt,
  password,
  problem,
  said,
  submit,
  userName,
} from "./session-tools.ts";

test("signed in without the server, the areas are there with a word about it", async ({
  page,
  server,
}) => {
  let answers = false;
  server.put((asked, forward) =>
    asked.path.startsWith("/api/") && !answers ? Promise.resolve(null) : forward(),
  );
  await page.goto("/calendar");
  await expect(heading(page)).toHaveText("Calendar");
  await expect(problem(page)).toContainText("Your household could not be opened.");
  await expect(problem(page)).toContainText("The server does not answer.");
  await expect(problem(page).getByRole("button", { name: "Sign out" })).toBeVisible();
  // On every screen, and asked for only when something changed.
  await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await expect(problem(page)).toBeVisible();
  const before = server.asked.filter(asksHousehold).length;
  await page.waitForTimeout(500);
  expect(server.asked.filter(asksHousehold)).toHaveLength(before);
  answers = true;
  await lookAgain(page);
  await expect(problem(page)).toHaveCount(0);
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  // Nothing is wrong any more, so nothing is asked for.
  const after = server.asked.length;
  await lookAgain(page);
  await page.waitForTimeout(300);
  expect(server.asked).toHaveLength(after);
});

for (const [failure, words, button] of [
  ["other_household", "Do not sign out: that would delete what opens your household", "Try again"],
  ["out_of_step", "you are then asked before anything is lost", "Try again"],
  ["too_new", "A newer version of the app wrote this.", "Load the page again"],
  ["not_loaded", "A part of the app did not load.", "Load the page again"],
] as const) {
  test(`a household that does not open says why, and what helps: ${failure}`, async ({ page }) => {
    await fakes(page, { open: { failure } });
    await page.goto("/");
    await expect(problem(page)).toContainText(words);
    await expect(problem(page).getByRole("button")).toHaveText([button, "Sign out"]);
    // The screen is there all the same.
    await expect(heading(page)).toHaveText("Today");
    if (button === "Load the page again") {
      const loaded = page.waitForEvent("load");
      await problem(page).getByRole("button", { name: button }).click();
      await loaded;
      await expect(problem(page)).toBeVisible();
    }
  });
}

test("whoever seems signed in is not shown out because the keeper fails", async ({ page }) => {
  await fakes(page, { state: { failure: "failed" } });
  await page.goto("/history");
  await expect(problem(page)).toContainText("Something went wrong here.");
  await expect(heading(page)).toHaveText("History");
  await expect(page.locator("form")).toHaveCount(0);
  await expect(problem(page).getByRole("button")).toHaveText(["Try again", "Sign out"]);
});

test("a server without a household begins with its setup code, at every address", async ({
  newServer,
  stranger,
}) => {
  const page = await openAt(stranger, newServer, "/calendar");
  await expect(heading(page)).toHaveText("Set up this server");
  await expect(page.getByRole("textbox", { name: "Setup code" })).toBeVisible();
  await expect(password(page)).toHaveCount(0);
});

test("Household shows its name, its members and who manages it", async ({ page }) => {
  await fakes(page, {});
  await page.goto("/household");
  const main = page.getByRole("main");
  await expect(main.getByRole("heading", { level: 2 }).first()).toHaveText("Rue des Lilas");
  await expect(main.getByRole("listitem")).toHaveText([/^Léa\s*You\s*Manager$/, "Noé"]);
  await expect(main).not.toContainText("cannot be read");
});

for (const [what, changes, words, listed] of [
  [
    "a name",
    { members: [home.members[0], { id: "2", name: null, manager: false }], of: "2" },
    "The name of at least one member cannot be read on this device.",
    "Name not readable",
  ],
  [
    "the settings",
    { name: null, timeZone: null, firstDay: null, of: null },
    "The name and settings of the household cannot be read on this device.",
    "Noé",
  ],
  [
    "the name of a former member",
    { of: "3" },
    "The name of a former member cannot be read on this device.",
    "Noé",
  ],
] as const) {
  test(`what cannot be read is told, and the rest is shown: ${what}`, async ({ page }) => {
    const { of, ...changed } = changes;
    const open = { ...home, ...changed, unread: [{ of, why: "broken", by: null }] } as Household;
    await fakes(page, { open });
    await page.goto("/household");
    const main = page.getByRole("main");
    await expect(main).toContainText(words);
    await expect(main.getByText(/cannot be read on this device/)).toHaveCount(1);
    await expect(main.getByRole("listitem").first()).toContainText("Léa");
    await expect(main.getByRole("listitem").last()).toHaveText(listed);
    await expect(problem(page)).toHaveCount(0);
    await expect(main.getByRole("heading", { level: 2 }).first()).toHaveText(
      open.name ?? "Name not readable",
    );
  });
}

for (const why of ["older", "swapped", "missing"] as const) {
  test(`what the server does not give is not blamed on the device: ${why}`, async ({ page }) => {
    const members = [home.members[0], { id: "2", name: null, manager: false }];
    const unread = [null, "2", "3"].map((of) => ({ of, why, by: null }));
    const open = { ...home, name: null, timeZone: null, firstDay: null, members, unread };
    await fakes(page, { open: open as Household });
    await page.goto("/household");
    const main = page.getByRole("main");
    for (const words of [
      "The server does not give the right name and settings of the household.",
      "The server does not give the right name of at least one member.",
      "The server does not give the right name of a former member.",
    ]) {
      await expect(main).toContainText(words);
    }
    // What to do is said once.
    await expect(main.getByText(/copied back from an earlier day/)).toHaveCount(1);
    await expect(main).not.toContainText("cannot be read");
  });
}

test("no area says that it is empty while the household is not open", async ({ page }) => {
  await fakes(page, { open: { failure: "unreachable" } });
  for (const path of ["/", "/calendar", "/history", "/chores"]) {
    await page.goto(path);
    await expect(problem(page)).toContainText("Your household could not be opened.");
    await expect(page.getByRole("main")).not.toContainText(/ yet\./);
  }
});

test.describe("on a journey", () => {
  test.use({ timezoneId: "Pacific/Auckland" });

  test("the date in the header is that of the household", async ({ page }) => {
    // The 29th in Auckland, and still the 28th in Paris.
    await page.clock.setFixedTime(new Date("2026-12-28T20:00:00Z"));
    await page.goto("/household");
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
    await expect(page.getByRole("banner").locator("time")).toHaveText("Monday, December 28");
    await expect(page.getByRole("main").getByText(/Weeks start on/)).toContainText("December 28");
  });
});

for (const [where, answers, path, brief] of [
  ["before anyone knows who is here", {}, "/", "Waiting for the server…"],
  ["while the household opens", { state: "signedIn" }, "/household", "Opening your household…"],
  [
    "while someone signs in",
    { state: "signedOut" },
    "/",
    "Signing in… This can take a few seconds.",
  ],
] as const) {
  test(`a long wait says what may be in the way, ${where}`, async ({ server, stranger }) => {
    const page = await stranger.newPage();
    await page.clock.install();
    await answerInstead(page, answers);
    await page.goto(server.url + path);
    if ("state" in answers && answers.state === "signedOut") {
      await fillIn(page, "léa", "sesame");
      await submit(page).click();
    }
    await page.clock.runFor(1_000);
    await expect(page.getByText(brief)).toBeVisible();
    await page.clock.runFor(7_000);
    await expect(page.getByText(long)).toHaveCount(0);
    await page.clock.runFor(4_000);
    await expect(page.getByRole("status").getByText(long)).toBeVisible();
  });
}

test("another tab that does not answer is named", async ({ server, stranger }) => {
  const page = await stranger.newPage();
  await answerInstead(page, { state: { failure: "other_tab" } });
  await page.goto(server.url);
  await expect(page.getByRole("main")).toContainText("Another tab of this app does not answer.");
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
});

test("the way out stands at the end of Household", async ({ page }) => {
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  const parts = page.getByRole("main").locator("h2, button, a");
  await expect(parts).toHaveText([
    "Rue des Lilas",
    "Language",
    "Dates and numbers",
    "Appearance",
    "Sign out",
    "About",
    "What this server knows",
  ]);
});

test("a server without its data takes the keys of nobody", async ({ page, server }) => {
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  const connect = await server.loseData();
  await page.reload();
  await expect(problem(page)).toContainText("This server holds no household any more.");
  await expect(problem(page)).toContainText("do not sign out");
  await expect(page.locator("body")).not.toContainText("Rue des Lilas");
  expect(await leftBehind(page)).not.toMatchObject({ member: null });
  await connect();
  await problem(page).getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await expect(problem(page)).toHaveCount(0);
});

test("the first start asks first where this device was in a household", async ({
  page,
  server,
}) => {
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  const connect = await server.loseData();
  await page.reload();
  await problem(page).getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("This server is empty");
  await expect(page).toHaveTitle("This server is empty – Ritournelle");
  await expect(page.getByRole("main")).toContainText("Perhaps its data was not connected");
  await expect(page.locator("form")).toHaveCount(0);
  await page.reload();
  await expect(heading(page)).toHaveText("This server is empty");
  await connect();
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(heading(page)).toHaveText("Welcome back");

  await server.loseData();
  await page.reload();
  await page.getByRole("button", { name: "Set up a new household" }).click();
  await expect(heading(page)).toHaveText("Set up this server");
  await expect(heading(page)).toBeFocused();
});

const goOn = (page: Page) => page.getByRole("button", { name: "Go on with the older list" });
const member = (page: Page) => page.locator("[data-member]");

test("after a backup was put back as the guide says, the older list is a question", async ({
  page,
  server,
}) => {
  await page.goto("/household");
  await expect(member(page)).toHaveText(["Léa"]);
  const putBack = await server.backUp();
  for (const [at, name] of ["Hugo", "Zoé"].entries()) {
    await addMember(page, name);
    await page.reload();
    await expect(member(page)).toHaveCount(at + 2);
  }
  await putBack();
  // It ends every session, so this is the first that anyone notices.
  await page.reload();
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(said(page)).toContainText("This device is not signed in any more.");
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();

  await expect(said(page)).toContainText("at least 2 changes are missing");
  await expect(said(page)).toContainText(
    "Someone who was removed since then may be in the household",
  );
  await expect(said(page)).toContainText("but not through this app");
  // The answer is about what was typed, so that stays as it is until then.
  await expect(password(page)).toHaveValue(lilas.password);
  await expect(password(page)).toHaveAttribute("readonly");
  await expect(userName(page)).toHaveAttribute("readonly");
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");
  // The careful way comes first, also for the keyboard.
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Not now" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(said(page)).toBeEmpty();
  await expect(heading(page)).toBeFocused();
  await expect(password(page)).toHaveValue("");
  await expect(goOn(page)).toHaveCount(0);

  // The question comes back until it is answered with yes.
  await password(page).fill(lilas.password);
  await submit(page).click();
  await goOn(page).click();
  await expect(member(page)).toHaveText(["Léa"]);
  await page.reload();
  await expect(member(page)).toHaveText(["Léa"]);
  await expect(problem(page)).toHaveCount(0);
});

test("a yes to one older list is none to another", async ({ page, server }) => {
  const lists: Buffer[] = [];
  let given: Buffer | undefined;
  server.put(async (asked, forward) => {
    const answer = await forward();
    if (!asksHousehold(asked) || answer.status !== 200) {
      return answer;
    }
    lists.push(answer.body);
    const body = given ?? answer.body;
    return { ...answer, headers: { ...answer.headers, "content-length": `${body.length}` }, body };
  });
  await page.goto("/household");
  await expect(member(page)).toHaveText(["Léa"]);
  const [first] = lists;
  let yesterday: Buffer | undefined;
  for (const [at, name] of ["Hugo", "Zoé", "Ana"].entries()) {
    await addMember(page, name);
    lists.length = 0;
    await page.reload();
    await expect(member(page)).toHaveCount(at + 2);
    if (name === "Zoé") {
      yesterday = lists[0];
    }
  }
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("Welcome back");
  given = yesterday;
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(said(page)).toContainText("at least 1 change is missing");
  // Between the question and the answer, the server goes back further.
  given = first;
  await goOn(page).click();
  await expect(said(page)).toContainText("at least 3 changes are missing");
  await expect(member(page)).toHaveCount(0);
  given = yesterday;
  await goOn(page).click();
  await expect(said(page)).toContainText("at least 1 change is missing");
  await goOn(page).click();
  await expect(member(page)).toHaveText(["Léa", "Hugo", "Zoé"]);
});

test("another household takes the place of the one before only after a yes", async ({
  page,
  server,
  stranger,
}) => {
  await page.goto("/household");
  await expect(member(page)).toHaveText(["Léa"]);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("Welcome back");
  await server.loseData();
  const { keeper } = await prepared(stranger, server);
  expect(await keeper.setUp()).toHaveProperty("name", lilas.householdName);

  await page.reload();
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(said(page)).toContainText("another household than the one that this device was in");
  await expect(goOn(page)).toHaveCount(0);
  await page.getByRole("button", { name: "Not now" }).click();
  await password(page).fill(lilas.password);
  await submit(page).click();
  await page.getByRole("button", { name: "Go on to this household" }).click();
  await expect(member(page)).toHaveText(["Léa"]);
  await page.getByRole("button", { name: "Sign out" }).click();
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  // From now on, this is the one that the device knows.
  await expect(member(page)).toHaveText(["Léa"]);
});
