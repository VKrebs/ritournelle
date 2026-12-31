// Signing in and out, against a real server of its own for each test.
import { type BrowserContext, expect, type Page } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import { type Answers, answerInstead } from "./fake-keeper.ts";
import { type Asked, answerWith, lilas, newStranger, type Server, test } from "./households.ts";
import { addMember } from "./keeper-tools.ts";

const phone = { width: 390, height: 844 };
const computer = { width: 1280, height: 800 };

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const userName = (page: Page) => page.getByRole("textbox", { name: "User name" });
const password = (page: Page) => page.getByLabel("Password", { exact: true });
const submit = (page: Page) => page.getByRole("button", { name: "Sign in", exact: true });
/** What is said under the button, which a screen reader says too. */
const said = (page: Page) => page.locator("form").getByRole("status").last();
const problem = (page: Page) => page.getByRole("region", { name: "Warning" });

async function fillIn(page: Page, name: string, secret: string) {
  await userName(page).fill(name);
  await password(page).fill(secret);
}

/** Opens an address in a browser that was never here. */
async function openAt(stranger: BrowserContext, server: Server, path = "/"): Promise<Page> {
  const page = await stranger.newPage();
  await page.goto(server.url + path);
  return page;
}

const asks = (method: string, path: string) => (asked: Asked) =>
  asked.method === method && asked.path === path;
const asksSession = asks("GET", "/api/session");
const asksHousehold = asks("GET", "/api/household");
const signsIn = asks("POST", "/api/session");

/** The browser says that the page is looked at again. */
const lookAgain = (page: Page) =>
  page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));

/** Notes every heading and message that was on the screen, from the first drawing on. */
async function noteScreens(page: Page) {
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.assign(window, { seen });
    new MutationObserver(() => {
      for (const part of document.querySelectorAll("h1, nav, form, [role=status]")) {
        const what = part.matches("nav, form") ? part.localName : (part.textContent ?? "");
        if (what !== "" && !seen.includes(what)) {
          seen.push(what);
        }
      }
    }).observe(document, { childList: true, subtree: true, characterData: true });
  });
  return () => page.evaluate(() => (window as unknown as { seen: string[] }).seen);
}

/** Lets a request wait until it is released. */
function gate() {
  let release = () => {};
  const open = new Promise<void>((resolve) => (release = resolve));
  return { open, release: () => release() };
}

for (const viewport of [phone, computer]) {
  test(`someone signs in, and is where they wanted to go, ${viewport.width} px`, async ({
    server,
    stranger,
  }) => {
    const page = await openAt(stranger, server, "/chores");
    await page.setViewportSize(viewport);
    await expect(heading(page)).toHaveText("Welcome back");
    // As a phone writes it: a capital, and a space after its suggestion.
    await fillIn(page, "Léa ", lilas.password);
    await submit(page).click();
    await expect(heading(page)).toHaveText("Chores");
    await expect(heading(page)).toBeFocused();
    await expect(page).toHaveURL(`${server.url}/chores`);
    await expect(page).toHaveTitle("Chores – Ritournelle");
    await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
    await expect(page.getByRole("main")).toContainText("Rue des Lilas");
    // Once for the sign-in: the household that came with it is not asked for again.
    expect(server.asked.filter(asksHousehold)).toHaveLength(1);
    await page.reload();
    await expect(heading(page)).toHaveText("Household");
  });
}

test("someone signs in with the keyboard alone", async ({ server, stranger }) => {
  const page = await openAt(stranger, server);
  await expect(heading(page)).toBeVisible();
  for (let step = 0; step < 4; step += 1) {
    await page.keyboard.press("Tab");
  }
  await page.keyboard.type(lilas.userName);
  await page.keyboard.press("Tab");
  await page.keyboard.type("not the password");
  await page.keyboard.press("Enter");
  await expect(password(page)).toHaveAttribute("aria-invalid", "true");
  await expect(password(page)).toBeFocused();
  await page.keyboard.type(lilas.password);
  await page.keyboard.press("Enter");
  await expect(heading(page)).toHaveText("Today");
  await expect(heading(page)).toBeFocused();
});

test("a wrong user name and a wrong password are told in the same way", async ({
  server,
  stranger,
}) => {
  const page = await openAt(stranger, server);
  const told: unknown[] = [];
  for (const [name, secret] of [
    [lilas.userName, "not the password"],
    ["nobody", lilas.password],
  ] as const) {
    await fillIn(page, name, secret);
    await submit(page).click();
    await expect(password(page)).toHaveValue("");
    await expect(password(page)).toBeFocused();
    await expect(userName(page)).toHaveValue(name);
    told.push(
      await page.locator("input").evaluateAll((fields) =>
        fields.map((field) => ({
          invalid: field.getAttribute("aria-invalid"),
          words: document.getElementById(field.getAttribute("aria-describedby") ?? "")?.textContent,
        })),
      ),
    );
    // The field says it, so nothing else on the page says it a second time.
    await expect(said(page)).toBeEmpty();
    await expect(page.getByText("The user name or the password is wrong.")).toHaveCount(1);
  }
  const both = { invalid: "true", words: "The user name or the password is wrong." };
  expect(told).toEqual([
    [both, both],
    [both, both],
  ]);
  // The message is about the last try, and goes with the next one.
  await fillIn(page, lilas.userName, `${lilas.password} `);
  await submit(page).click();
  await expect(said(page)).toHaveText("The password began or ended with a space. Was that meant?");
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("after too many tries the time left is said, and the button comes back", async ({
  server,
  stranger,
}) => {
  server.put(async (asked, forward) => {
    if (!signsIn(asked)) {
      return forward();
    }
    const answer = answerWith(429, "application/json", '{"error":"wait"}');
    return { ...answer, headers: { ...answer.headers, "retry-after": "30" } };
  });
  const page = await stranger.newPage();
  await page.clock.install();
  await page.goto(server.url);
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(said(page)).toHaveText("Too many tries with this user name. Please wait a little.");
  const left = page.getByText(/^You can try again in/);
  await expect(left).toHaveText(/ (30|29) seconds\.$/);
  // It changes each second, so a screen reader must not say it each time.
  expect(await left.evaluate((it) => it.closest("[role=status], [role=alert]"))).toBeNull();
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");
  await expect(password(page)).toHaveValue(lilas.password);
  const before = server.asked.length;
  await submit(page).click({ force: true });
  await password(page).press("Enter");
  await page.clock.runFor(20_000);
  await expect(left).toHaveText(/ (10|9) seconds\.$/);
  // A laptop that slept meanwhile counts the time that has passed.
  await page.clock.fastForward(60_000);
  await expect(left).toHaveCount(0);
  await expect(said(page)).toHaveText("You can try again now.");
  await expect(submit(page)).not.toHaveAttribute("aria-disabled");
  expect(server.asked).toHaveLength(before);
  server.put((_, forward) => forward());
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("without the server the password stays in its field", async ({ server, stranger }) => {
  const page = await openAt(stranger, server);
  await expect(heading(page)).toHaveText("Welcome back");
  await fillIn(page, lilas.userName, lilas.password);
  await server.stop();
  await submit(page).click();
  await expect(said(page)).toHaveText(
    "The server does not answer. Check your connection, or tell the person who runs the server.",
  );
  await expect(password(page)).toHaveValue(lilas.password);
  await expect(password(page)).not.toHaveAttribute("aria-invalid");
  await expect(submit(page)).toBeFocused();
  await server.restart();
  await submit(page).click();
  await expect(heading(page)).toHaveText("Today");
});

test("a second tap does nothing, and the screen says what goes on", async ({
  server,
  stranger,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    if (signsIn(asked)) {
      await open;
    }
    return forward();
  });
  const page = await openAt(stranger, server);
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).dblclick();
  await expect(said(page)).toHaveText("Signing in… This can take a few seconds.");
  await expect(submit(page)).toHaveAttribute("aria-disabled", "true");
  await submit(page).click({ force: true });
  await password(page).press("Enter");
  // What is being sent stays what is in the fields.
  await expect(userName(page)).toHaveAttribute("readonly");
  await expect.poll(() => server.asked.filter(signsIn)).toHaveLength(1);
  release();
  await expect(heading(page)).toHaveText("Today");
  expect(server.asked.filter(signsIn)).toHaveLength(1);
});

test("whoever is signed in never sees the sign-in screen", async ({ page, server }) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    await (asked.path.startsWith("/api/") && open);
    return forward();
  });
  const seen = await noteScreens(page);
  await page.goto("/calendar");
  await expect(heading(page)).toHaveText("Calendar");
  release();
  await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  const screens = await seen();
  expect(screens).toContain("nav");
  expect(screens).not.toContain("form");
  expect(screens).not.toContain("Welcome back");
});

test("whoever is not signed in never sees the areas, and waits without a claim", async ({
  server,
  stranger,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    await (asksSession(asked) && open);
    return forward();
  });
  const page = await stranger.newPage();
  const seen = await noteScreens(page);
  await page.goto(`${server.url}/calendar`);
  await expect(page.getByRole("banner")).toBeVisible();
  // Only the frame at first, and after a moment what is awaited.
  expect(await seen()).toEqual([]);
  await expect(page.getByRole("main").getByRole("status")).toHaveText("Waiting for the server…");
  release();
  await expect(heading(page)).toHaveText("Welcome back");
  expect(await seen()).toEqual(["Waiting for the server…", "Welcome back", "form"]);
});

for (const [how, again] of [
  ["a tap", (page: Page) => page.getByRole("button", { name: "Try again" }).click()],
  ["being online again", (page: Page) => page.evaluate(() => dispatchEvent(new Event("online")))],
  ["being looked at again", lookAgain],
] as const) {
  test(`without the server the screen says so, and goes on after ${how}`, async ({
    server,
    stranger,
  }) => {
    let answers = false;
    server.put((asked, forward) =>
      asked.path.startsWith("/api/") && !answers ? Promise.resolve(null) : forward(),
    );
    const page = await openAt(stranger, server);
    await expect(heading(page)).toHaveText("The app cannot open yet");
    await expect(page.getByRole("main")).toContainText("The server does not answer.");
    await expect(page.getByRole("navigation")).toHaveCount(0);
    // About needs no server.
    await page.getByRole("link", { name: "About" }).click();
    await expect(heading(page)).toHaveText("About");
    await page.goBack();
    await expect(heading(page)).toHaveText("The app cannot open yet");
    // Still nothing: it stays, and asks no more by itself.
    const before = server.asked.filter(asksSession).length;
    await again(page);
    await expect.poll(() => server.asked.filter(asksSession)).toHaveLength(before + 1);
    await expect(page.getByRole("button", { name: "Try again" })).not.toHaveAttribute(
      "aria-disabled",
    );
    await page.waitForTimeout(300);
    expect(server.asked.filter(asksSession)).toHaveLength(before + 1);
    answers = true;
    await again(page);
    await expect(heading(page)).toHaveText("Welcome back");
  });
}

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

const home: Household = {
  name: "Rue des Lilas",
  timeZone: "Europe/Paris",
  firstDay: 1,
  me: "1",
  members: [
    { id: "1", name: "Léa", manager: true },
    { id: "2", name: "Noé", manager: false },
  ],
  unread: [],
};
/** The question of a sign-in for which the server has less than this browser once saw. */
const older = "The server has an older state of your household than this browser knows.";

test("an older state on the server is a question, and not now is an answer", async ({
  server,
  stranger,
}) => {
  const page = await stranger.newPage();
  await answerInstead(page, { state: "signedOut", signIn: { failure: "out_of_step" } });
  await page.goto(server.url);
  await fillIn(page, "léa", "sesame");
  await submit(page).click();
  await expect(said(page)).toContainText(older);
  await expect(said(page)).toContainText("Either a backup was restored, or someone has tampered");
  // The answer is about what was typed, so that stays as it is until then.
  await expect(password(page)).toHaveValue("sesame");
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
  await expect(userName(page)).toHaveValue("léa");
  await expect(submit(page)).not.toHaveAttribute("aria-disabled");
  await expect(page.getByRole("button", { name: "Go on with the older state" })).toHaveCount(0);
});

test("whoever knows of the backup goes on with the older state", async ({ server, stranger }) => {
  const page = await stranger.newPage();
  const signIn = [{ failure: "out_of_step" as const }, home];
  await answerInstead(page, { state: "signedOut", signIn });
  await page.goto(`${server.url}/calendar`);
  await fillIn(page, "léa", "sesame");
  await submit(page).click();
  await page.getByRole("button", { name: "Go on with the older state" }).click();
  await expect(heading(page)).toHaveText("Calendar");
});

const fakes = (page: Page, answers: Answers) =>
  answerInstead(page, { state: "signedIn", open: home, ...answers });

for (const [failure, words, button] of [
  ["other_household", "Either the server was set up anew, or someone has tampered", "Try again"],
  ["out_of_step", "you are then asked whether to go on with the older state", "Try again"],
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

/** What opens the household, if the browser still keeps it, and all of its `localStorage`. */
function leftBehind(page: Page) {
  return page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const opening = indexedDB.open("ritournelle");
        opening.onerror = () => reject(opening.error);
        opening.onsuccess = () => {
          const reading = opening.result.transaction("kept").objectStore("kept").get("member");
          reading.onsuccess = () => {
            opening.result.close();
            resolve({ member: reading.result ?? null, storage: { ...localStorage } });
          };
        };
      }),
  );
}

for (const viewport of [phone, computer]) {
  test(`signing out takes everything away, in every tab, ${viewport.width} px`, async ({
    page,
    context,
    server,
  }) => {
    await page.setViewportSize(viewport);
    const other = await context.newPage();
    await other.goto("/household");
    await expect(other.getByRole("main")).toContainText("Rue des Lilas");
    await page.goto("/household");
    const main = page.getByRole("main");
    await expect(main).toContainText("You will need your password to come back.");
    await main.getByRole("button", { name: "Sign out" }).click();
    for (const tab of [page, other]) {
      await expect(heading(tab)).toHaveText("Welcome back");
      await expect(tab.locator("body")).not.toContainText("Rue des Lilas");
      await expect(tab.getByRole("navigation")).toHaveCount(0);
    }
    await expect(heading(page)).toBeFocused();
    expect(await leftBehind(page)).toEqual({ member: null, storage: {} });
    expect(await context.cookies()).toEqual([]);
    expect(server.asked.filter(asks("DELETE", "/api/session"))).toHaveLength(1);

    // Whoever comes next sees where they are, also in the other tab.
    await fillIn(page, lilas.userName, lilas.password);
    await submit(page).click();
    for (const tab of [page, other]) {
      await expect(tab.getByRole("main")).toContainText("Rue des Lilas");
    }
  });
}

test("signing out without the server says what is left of it", async ({ page, server }) => {
  await page.goto("/");
  await expect(heading(page)).toHaveText("Today");
  await server.stop();
  await lookAgain(page);
  await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByRole("main")).toContainText("But the server could not be told");
  // It stays until the next try to sign in.
  await page.waitForTimeout(300);
  await expect(page.getByRole("main")).toContainText("But the server could not be told");
  expect(await leftBehind(page)).toMatchObject({ member: null });
  await server.restart();
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("Household");
});

/** Runs this in the worker of the app before anything of its own, until it is given up. */
async function changeWorker(page: Page, code: string) {
  const file = "**/assets/worker-*.js";
  await page.route(file, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, body: `${code}\n${await answer.text()}` });
  });
  return () => page.unroute(file);
}

test("a browser that does not delete the keys says so, and asks for no password", async ({
  page,
}) => {
  const giveUp = await changeWorker(
    page,
    "IDBObjectStore.prototype.delete = () => { throw new DOMException('Refused.'); };",
  );
  await page.goto("/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await page.getByRole("button", { name: "Sign out" }).click();
  const expectLeft = async () => {
    await expect(heading(page)).toHaveText("Something is left on this device");
    await expect(page.getByRole("main")).toContainText("the browser did not delete");
    // Nobody can sign in here before.
    await expect(page.locator("form")).toHaveCount(0);
    await expect(page.locator("body")).not.toContainText("Rue des Lilas");
  };
  await expectLeft();
  await expect(page).toHaveTitle("Something is left on this device – Ritournelle");
  // The keeper says that someone is signed in, which leads nowhere.
  await lookAgain(page);
  await page.waitForTimeout(300);
  await expectLeft();
  const again = page.getByRole("button", { name: "Load the page again" });
  await again.click();
  await expectLeft();
  // Once the browser does it, everything is as after any sign-out.
  await giveUp();
  await again.click();
  await expect(page.locator("form")).toBeVisible();
  expect(await leftBehind(page)).toMatchObject({ member: null });
});

test("with a storage that cannot be read, signing out is the way on, in every tab", async ({
  page,
  context,
}) => {
  const other = await context.newPage();
  for (const tab of [page, other]) {
    await changeWorker(
      tab,
      "IDBObjectStore.prototype.get = () => { throw new DOMException('Refused.'); };",
    );
    await tab.goto("/");
    await expect(problem(tab)).toContainText("Something went wrong here.");
  }
  await problem(page).getByRole("button", { name: "Sign out" }).click();
  for (const tab of [page, other]) {
    await expect(heading(tab)).toHaveText("Welcome back");
  }
  // It stays so, though the keeper cannot tell that nobody is signed in.
  await page.waitForTimeout(500);
  for (const tab of [page, other]) {
    await lookAgain(tab);
    await expect(tab.locator("form")).toBeVisible();
    await expect(tab.getByRole("navigation")).toHaveCount(0);
  }
});

test("whoever signs out while the household opens is not told that it was ended", async ({
  page,
  server,
}) => {
  const { open, release } = gate();
  server.put(async (asked, forward) => {
    const answer = await forward();
    await (asksHousehold(asked) && open);
    return answer;
  });
  await page.goto("/household");
  await expect.poll(() => server.asked.filter(asksHousehold)).toHaveLength(1);
  await page.getByRole("button", { name: "Sign out" }).click();
  // The keeper waits a few seconds for what is under way.
  await expect(heading(page)).toHaveText("Welcome back", { timeout: 10_000 });
  release();
  await page.waitForTimeout(500);
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByText("This device is not signed in any more.")).toHaveCount(0);
});

test("a backup that was restored is a question at the next sign-in", async ({ page, server }) => {
  await page.goto("/household");
  await expect(page.locator("[data-member]")).toHaveText(["Léa"]);
  await addMember(page, "Hugo");
  await page.reload();
  await expect(page.locator("[data-member]")).toHaveText(["Léa", "Hugo"]);
  await server.goBack();
  await page.reload();
  await expect(problem(page)).toContainText("The server has an older state of your household");
  await problem(page).getByRole("button", { name: "Sign out" }).click();

  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(said(page)).toContainText(older);
  // The question comes back until it is answered with yes.
  await page.getByRole("button", { name: "Not now" }).click();
  await password(page).fill(lilas.password);
  await submit(page).click();
  await page.getByRole("button", { name: "Go on with the older state" }).click();
  await expect(page.locator("[data-member]")).toHaveText(["Léa"]);
  await expect(problem(page)).toHaveCount(0);
  await page.reload();
  await expect(page.locator("[data-member]")).toHaveText(["Léa"]);
  await expect(problem(page)).toHaveCount(0);
});

const long = "This takes longer than usual. If this app is open in other tabs, close them.";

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

test("a sign-out that did not happen is told beside its button", async ({ page }) => {
  await fakes(page, { signOut: { failure: "failed" } });
  await page.goto("/household");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByText("Something went wrong here.")).toBeVisible();
  await expect(heading(page)).toHaveText("Household");
  await expect(page.getByRole("button", { name: "Sign out" })).not.toHaveAttribute("aria-disabled");
});

test("a session that is over leads to the sign-in screen, and back", async ({
  page,
  server,
  browser,
}) => {
  await page.goto("/household");
  // The areas are there before the household is, and a session that ends meanwhile is told at once.
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  await page.getByRole("navigation").getByRole("link", { name: "History" }).click();
  await expect(heading(page)).toHaveText("History");
  // Ended elsewhere, with the same cookie.
  const cookies = await page.context().cookies();
  const elsewhere = await newStranger(browser);
  await elsewhere.addCookies(cookies);
  const status = await elsewhere.request
    .delete(`${server.url}/api/session`, { headers: { origin: server.url } })
    .then((answer) => answer.status());
  expect(status).toBe(204);
  await elsewhere.close();

  await page.reload();
  await expect(heading(page)).toHaveText("Welcome back");
  await expect(page.getByRole("main")).toContainText("This device is not signed in any more.");
  await fillIn(page, lilas.userName, lilas.password);
  await submit(page).click();
  await expect(heading(page)).toHaveText("History");
});
