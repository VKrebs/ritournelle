// The first start of a server, from its setup code to the household, against the real program.
import { readFile } from "node:fs/promises";
import AxeBuilder from "@axe-core/playwright";
import { type BrowserContext, expect, type Page } from "@playwright/test";
import {
  type Asked,
  type Between,
  test as base,
  lilas,
  newStranger,
  type Server,
} from "./households.ts";

const phone = { width: 390, height: 844 };
const computer = { width: 1280, height: 800 };

const words = {
  en: {
    steps: ["Step 1 of 4", "Step 2 of 4", "Step 3 of 4", "Step 4 of 4"],
    titles: ["Set up this server", "Your household", "How you sign in", "Your recovery code"],
    code: "Setup code",
    household: "Name of the household",
    name: "Your name",
    zone: "Time zone",
    firstDay: "First day of the week",
    monday: "Monday",
    userName: "User name",
    password: "Password",
    again: "The same password again",
    lastFour: "The last 4 characters of the code",
    next: "Continue",
    back: "Back",
    create: "Create the household",
    today: "Today",
  },
  fr: {
    steps: ["Étape 1 sur 4", "Étape 2 sur 4", "Étape 3 sur 4", "Étape 4 sur 4"],
    titles: ["Installer ce serveur", "Votre foyer", "Votre connexion", "Votre code de secours"],
    code: "Code d’installation",
    household: "Nom du foyer",
    name: "Votre nom",
    zone: "Fuseau horaire",
    firstDay: "Premier jour de la semaine",
    monday: "Lundi",
    userName: "Nom d’utilisateur",
    password: "Mot de passe",
    again: "Le même mot de passe encore une fois",
    lastFour: "Les 4 derniers caractères du code",
    next: "Continuer",
    back: "Retour",
    create: "Créer le foyer",
    today: "Aujourd’hui",
  },
} as const;
type Words = (typeof words)["en" | "fr"];
const { en } = words;

const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
/** What is said under the button. */
const said = (page: Page) => page.locator("form").getByRole("status").last();
const shownCode = async (page: Page) =>
  ((await page.locator("[data-recovery-code]").textContent()) ?? "").trim().replace(/\s+/g, "-");

const asks = (method: string, path: string) => (asked: Asked) =>
  asked.method === method && asked.path === path;
const setsUp = asks("POST", "/api/setup");

async function expectStep(page: Page, step: 1 | 2 | 3 | 4, said: Words = en) {
  await expect(heading(page)).toHaveText(said.titles[step - 1] as string);
  await expect(page.getByRole("main")).toContainText(said.steps[step - 1] as string);
}

/** Goes through the steps up to this one, as someone does who makes no mistake. */
async function goTo(page: Page, server: Server, step: 2 | 3 | 4, said: Words = en) {
  await field(page, said.code).fill(await server.code());
  await button(page, said.next).click();
  await expectStep(page, 2, said);
  if (step === 2) {
    return;
  }
  await field(page, said.household).fill(lilas.householdName);
  await field(page, said.name).fill(lilas.name);
  await button(page, said.next).click();
  await expectStep(page, 3, said);
  if (step === 3) {
    return;
  }
  await field(page, said.userName).fill(lilas.userName);
  await choose(page, lilas.password, said);
  await button(page, said.next).click();
  await expectStep(page, 4, said);
}

/** Types a password as it is chosen: twice. */
async function choose(page: Page, password: string, said: Words = en) {
  await field(page, said.password).fill(password);
  await field(page, said.again).fill(password);
}

async function create(page: Page, said: Words = en) {
  await field(page, said.lastFour).fill((await shownCode(page)).slice(-4));
  await button(page, said.create).click();
}

/** Whether the server has a household. */
async function state(server: Server): Promise<string> {
  const answer = await fetch(`${server.url}/api/session`);
  return ((await answer.json()) as { state: string }).state;
}

/** The new server, open in a browser that was never there. */
const test = base.extend<{ start: Page }>({
  start: async ({ newServer, stranger }, use) => {
    const page = await stranger.newPage();
    await page.goto(newServer.url);
    await expectStep(page, 1);
    await use(page);
  },
});

/** Opens a new server in a browser with these habits. */
async function openWith(
  browser: Parameters<typeof newStranger>[0],
  server: Server,
  options: Parameters<typeof browser.newContext>[0],
): Promise<[BrowserContext, Page]> {
  const context = await browser.newContext({
    storageState: { cookies: [], origins: [] },
    ...options,
  });
  const page = await context.newPage();
  await page.goto(server.url);
  return [context, page];
}

for (const [locale, viewport, said, zone, day] of [
  ["en-GB", phone, words.en, "Europe/London", "Monday"],
  ["fr-FR", computer, words.fr, "Europe/Paris", "Lundi"],
] as const) {
  test(`a whole first start, ${locale}, ${viewport.width} px`, async ({ browser, newServer }) => {
    const [context, page] = await openWith(browser, newServer, {
      locale,
      viewport,
      timezoneId: zone,
    });
    await expectStep(page, 1, said);
    await expect(page).toHaveTitle(`${said.titles[0]} – Ritournelle`);
    await expect(page.getByRole("main")).toContainText(
      "docker compose logs --no-log-prefix ritournelle ",
    );
    // As it can be typed: in small letters, with spaces.
    await field(page, said.code).fill(
      ` ${(await newServer.code()).toLowerCase().replaceAll("-", " ")}`,
    );
    await button(page, said.next).click();

    await expectStep(page, 2, said);
    await expect(heading(page)).toBeFocused();
    await expect(page).toHaveTitle(`${said.titles[1]} – Ritournelle`);
    // Taken from the device.
    await expect(field(page, said.zone)).toHaveValue(zone);
    await expect(field(page, said.firstDay).locator("option:checked")).toHaveText(day);
    await field(page, said.zone).selectOption("Europe/Rome");
    await field(page, said.household).fill(" Rue  des Lilas ");
    await field(page, said.name).fill("Léa ");
    await button(page, said.next).click();

    await expectStep(page, 3, said);
    await field(page, said.userName).fill("Léa ");
    await choose(page, lilas.password, said);
    await button(page, said.next).click();

    await expectStep(page, 4, said);
    expect(await shownCode(page)).toMatch(/^[0-9A-HJKMNP-TV-Z]{4}(-[0-9A-HJKMNP-TV-Z]{4}){6}$/);
    expect(await state(newServer)).toBe("new");
    await create(page, said);

    await expect(heading(page)).toHaveText(said.today);
    await expect(heading(page)).toBeFocused();
    await page.goto(`${newServer.url}/household`);
    const main = page.getByRole("main");
    await expect(main.getByRole("heading", { level: 2 }).first()).toHaveText("Rue des Lilas");
    await expect(main.getByRole("listitem")).toContainText(["Léa"]);
    expect(newServer.asked.filter(setsUp)).toHaveLength(1);
    await context.close();

    // The password alone opens it elsewhere.
    const [elsewhere, other] = await openWith(browser, newServer, { locale: "en-US" });
    await field(other, "User name").fill("léa");
    await field(other, "Password").fill(lilas.password);
    await button(other, "Sign in").click();
    await expect(heading(other)).toHaveText("Today");
    await elsewhere.close();
  });
}

test("a wrong setup code is told, and nothing else is asked for", async ({ start, newServer }) => {
  await button(start, en.next).click();
  await expect(field(start, en.code)).toBeFocused();
  await expect(start.getByText("Enter the setup code.")).toBeVisible();
  for (const wrong of ["0000-0000-0000-0000", "no code", "x".repeat(300)]) {
    await field(start, en.code).fill(wrong);
    await start.keyboard.press("Enter");
    await expect(start.getByText("This is not the last code in the log.")).toBeVisible();
    await expect(field(start, en.code)).toBeFocused();
    await expect(field(start, en.code)).toHaveAttribute("aria-invalid", "true");
    await expectStep(start, 1);
  }
  await field(start, en.code).fill(await newServer.code());
  await start.keyboard.press("Enter");
  await expectStep(start, 2);
});

test("the way back keeps what was typed, and the recovery code if nothing changed", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  const first = await shownCode(start);
  await button(start, en.back).click();
  await expectStep(start, 3);
  await expect(heading(start)).toBeFocused();
  await expect(field(start, en.userName)).toHaveValue(lilas.userName);
  await expect(field(start, en.password)).toHaveValue(lilas.password);
  await button(start, en.back).click();
  await expect(field(start, en.household)).toHaveValue(lilas.householdName);
  await expect(field(start, en.name)).toHaveValue(lilas.name);
  // Someone may read these two pages before they give any name.
  await start.getByRole("link", { name: "What this server knows" }).click();
  await start.getByRole("link", { name: "Back to the setup" }).click();
  await expectStep(start, 2);
  await expect(field(start, en.household)).toHaveValue(lilas.householdName);
  await button(start, en.next).click();
  await button(start, en.next).click();
  await expectStep(start, 4);
  // What was written down still holds.
  expect(await shownCode(start)).toBe(first);
  const changed = start.getByText("This is a new code, as something was changed.");
  await expect(changed).toHaveCount(0);

  await button(start, en.back).click();
  await choose(start, "another long password for Léa");
  await button(start, en.next).click();
  await expectStep(start, 4);
  await expect(changed).toBeVisible();
  expect(await shownCode(start)).not.toBe(first);
  await create(start);
  await expect(heading(start)).toHaveText("Today");
});

test("closing the page before the end leaves nothing behind", async ({
  start,
  stranger,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  await field(start, en.lastFour).fill((await shownCode(start)).slice(-4));
  await start.close();
  expect(await state(newServer)).toBe("new");
  expect(newServer.asked.filter(setsUp)).toEqual([]);
  const next = await stranger.newPage();
  await next.goto(newServer.url);
  await expectStep(next, 1);
  await expect(field(next, en.code)).toHaveValue("");
  expect(await next.evaluate(() => ({ ...localStorage, ...sessionStorage }))).toEqual({});
});

test("the last characters are asked for, so that the code is on paper", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  await button(start, en.create).click();
  await expect(start.getByText("Type the last 4 characters.")).toBeVisible();
  await expect(field(start, en.lastFour)).toBeFocused();
  const code = await shownCode(start);
  await field(start, en.lastFour).fill(
    code.slice(0, 4) === code.slice(-4) ? "0000" : code.slice(0, 4),
  );
  await start.keyboard.press("Enter");
  await expect(start.getByText("These are not the last 4 characters.")).toBeVisible();
  await expect(field(start, en.lastFour)).toBeFocused();
  expect(newServer.asked.filter(setsUp)).toEqual([]);
  await field(start, en.lastFour).fill(code.slice(-4).toLowerCase());
  await start.keyboard.press("Enter");
  await expect(heading(start)).toHaveText("Today");
});

test("an answer that is lost on the way is asked for again, and lets the person in", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  const code = await shownCode(start);
  const lost: Between = async (asked, forward) => {
    const answer = await forward();
    return setsUp(asked) ? null : answer;
  };
  newServer.put(lost);
  await create(start);
  await expect(said(start)).toContainText("The server does not answer.");
  await expect(button(start, en.create)).toBeFocused();
  expect(await state(newServer)).toBe("signed_out");

  // Nothing else can be sent in its place, and what was sent is shown again.
  await button(start, en.back).click();
  await choose(start, "another long password for Léa");
  await button(start, en.next).click();
  await expectStep(start, 4);
  await expect(said(start)).toContainText("The server may have your household already.");
  expect(await shownCode(start)).toBe(code);
  await button(start, en.back).click();
  await expect(field(start, en.password)).toHaveValue(lilas.password);
  await button(start, en.next).click();

  newServer.put((_, forward) => forward());
  await create(start);
  await expect(heading(start)).toHaveText("Today");
});

test("a household that was created but does not open yet lets the person in all the same", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  newServer.put((asked, forward) =>
    asks("GET", "/api/household")(asked) ? Promise.resolve(null) : forward(),
  );
  await create(start);
  await expect(heading(start)).toHaveText("Today");
  await expect(start.getByText("Your household could not be opened.")).toBeVisible();
  newServer.put((_, forward) => forward());
  await button(start, "Try again").click();
  await expect(start.getByText("Your household could not be opened.")).toHaveCount(0);
});

test("a server that started again asks for its new code, and the recovery code stays", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  const code = await shownCode(start);
  await newServer.restart();
  await create(start);
  await expectStep(start, 1);
  await expect(field(start, en.code)).toBeFocused();
  await expect(start.getByText("This is not the last code in the log.")).toBeVisible();
  await field(start, en.code).fill(await newServer.code());
  await button(start, en.next).click();
  // Straight to where it went wrong.
  await expectStep(start, 4);
  expect(await shownCode(start)).toBe(code);
  await create(start);
  await expect(heading(start)).toHaveText("Today");
});

test("whoever comes second is led to the sign-in screen", async ({ start, newServer, browser }) => {
  const other = await newStranger(browser);
  const second = await other.newPage();
  await second.goto(newServer.url);
  await goTo(second, newServer, 4);
  const third = await other.newPage();
  await third.goto(newServer.url);
  await expectStep(third, 1);
  const code = await newServer.code();

  await goTo(start, newServer, 4);
  await create(start);
  await expect(heading(start)).toHaveText("Today");

  await create(second);
  await field(third, en.code).fill(code);
  await button(third, en.next).click();
  for (const page of [second, third]) {
    await expect(heading(page)).toHaveText("Welcome back");
    await expect(page.getByRole("main")).toContainText("This server is set up already.");
    await expect(field(page, en.password)).toHaveValue("");
  }
  await other.close();
});

/** Ends the worker as a browser short of memory does, and waits until the page knows of it. */
async function stopWorker(page: Page) {
  await page.workers()[0]?.evaluate(() => self.close());
  // It holds a lock for as long as it runs, and the page waits for that.
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const { held = [], pending = [] } = await navigator.locks.query();
        return [...held, ...pending].filter(({ name }) => name?.includes("keeper")).length;
      }),
    )
    .toBe(0);
}

test("a worker that stopped is no loss before anything was sent", async ({ start, newServer }) => {
  await goTo(start, newServer, 4);
  const first = await shownCode(start);
  await stopWorker(start);
  await create(start);
  await expectStep(start, 3);
  await expect(said(start)).toContainText("The app had to start again");
  await expect(field(start, en.password)).toHaveValue(lilas.password);
  await button(start, en.next).click();
  await expectStep(start, 4);
  expect(await shownCode(start)).not.toBe(first);
  await create(start);
  await expect(heading(start)).toHaveText("Today");
});

/** The server sets up the household, but its answers are lost. */
const answersLost: Between = async (_, forward) => {
  await forward();
  return null;
};

for (const [what, goOn] of [
  [
    "another password",
    async (page: Page) => {
      await button(page, en.back).click();
      await choose(page, "another long password for Léa");
      await button(page, en.next).click();
    },
  ],
  ["another try", create],
] as const) {
  test(`a household that was sent is not replaced after the worker stopped: ${what}`, async ({
    start,
    newServer,
  }) => {
    await goTo(start, newServer, 4);
    const code = await shownCode(start);
    /** Every recovery code that was on the screen from now on. */
    await start.evaluate(() => {
      const shown = new Set<string>();
      Object.assign(window, { shown });
      new MutationObserver(() => {
        const code = document.querySelector("[data-recovery-code]")?.textContent;
        if (code) {
          shown.add(code.trim().replace(/\s+/g, "-"));
        }
      }).observe(document, { childList: true, subtree: true, characterData: true });
    });
    newServer.put(answersLost);
    await create(start);
    await expect(said(start)).toContainText("The server does not answer.");
    await stopWorker(start);
    newServer.put((_, forward) => forward());
    await goOn(start);

    await expect(heading(start)).toHaveText("Welcome back");
    const main = start.getByRole("main");
    await expect(main).toContainText("This server has a household now.");
    await expect(main).toContainText("when you last pressed “Create the household”");
    await expect(main).not.toContainText("stays valid");
    const shown = await start.evaluate(() => [
      ...(window as unknown as { shown: Set<string> }).shown,
    ]);
    expect(shown.filter((one) => one !== code)).toEqual([]);
    // What it says is so.
    await field(start, en.userName).fill(lilas.userName);
    await field(start, en.password).fill("another long password for Léa");
    await button(start, "Sign in").click();
    await expect(main).toContainText("The user name or the password is wrong.");
    await field(start, en.password).fill(lilas.password);
    await button(start, "Sign in").click();
    await expect(heading(start)).toHaveText("Today");
  });
}

test("a household that never arrived is made anew after the worker stopped", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 4);
  const code = await shownCode(start);
  newServer.put(() => Promise.resolve(null));
  await create(start);
  await expect(said(start)).toContainText("The server does not answer.");
  await stopWorker(start);
  await button(start, en.back).click();
  await choose(start, "another long password for Léa");
  await button(start, en.next).click();
  // Nobody knows yet whether it arrived, so nothing is made in its place.
  await expect(said(start)).toContainText("The server does not answer.");
  await expectStep(start, 3);
  newServer.put((_, forward) => forward());
  await button(start, en.next).click();
  await expectStep(start, 4);
  expect(await shownCode(start)).not.toBe(code);
  await expect(start.getByRole("main")).toContainText("The earlier one opens nothing.");
  await create(start);
  await expect(heading(start)).toHaveText("Today");
});

test("of two tabs that set up a server at once, both end in the household", async ({
  start,
  newServer,
  stranger,
}) => {
  const other = await stranger.newPage();
  await other.goto(newServer.url);
  await goTo(start, newServer, 4);
  await goTo(other, newServer, 4);
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  let reached = false;
  newServer.put(async (asked, forward) => {
    const answer = await forward();
    if (setsUp(asked)) {
      reached = true;
      await held;
    }
    return answer;
  });
  await create(start);
  await expect.poll(() => reached).toBe(true);
  await create(other);
  release();
  for (const page of [start, other]) {
    await expect(heading(page)).toHaveText("Today");
    await page.getByRole("navigation").getByRole("link", { name: "Household" }).click();
    await expect(page.getByRole("main")).toContainText(lilas.householdName);
    await page.reload();
    await expect(page.getByRole("main")).toContainText(lilas.householdName);
  }
});

test("what was typed is forgotten once the server has a household", async ({
  start,
  newServer,
  browser,
}) => {
  await goTo(start, newServer, 4);
  const other = await newStranger(browser);
  const first = await other.newPage();
  await first.goto(newServer.url);
  await goTo(first, newServer, 4);
  await create(first);
  await expect(heading(first)).toHaveText("Today");
  await other.close();
  await create(start);
  await expect(heading(start)).toHaveText("Welcome back");

  // The same page begins again if the server is empty once more. The word that makes it look comes
  // from another tab otherwise.
  await newServer.loseData();
  await start.evaluate(() => new BroadcastChannel("ritournelle").postMessage("signedIn"));
  await expectStep(start, 1);
  await expect(field(start, en.code)).toHaveValue("");
  await field(start, en.code).fill(await newServer.code());
  await button(start, en.next).click();
  await expectStep(start, 2);
  await expect(field(start, en.household)).toHaveValue("");
  await expect(field(start, en.name)).toHaveValue("");
  await field(start, en.household).fill(lilas.householdName);
  await field(start, en.name).fill(lilas.name);
  await button(start, en.next).click();
  await expectStep(start, 3);
  for (const name of [en.userName, en.password, en.again]) {
    await expect(field(start, name)).toHaveValue("");
  }
});

test("a password is judged once typing stops, and again when it is sent", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 3);
  await start.clock.install();
  const password = field(start, en.password);
  const short = start.getByText("Use at least 16 characters.");
  await password.pressSequentially("sesame");
  await start.clock.runFor(500);
  await expect(short).toHaveCount(0);
  await password.pressSequentially("s");
  await start.clock.runFor(700);
  await expect(short).toHaveCount(0);
  await start.clock.runFor(500);
  await expect(short).toBeVisible();
  await expect(password).toHaveAttribute("aria-invalid", "true");
  // Said by a screen reader, as the focus is in the field already.
  expect(await short.evaluate((it) => it.closest("[role=status]") !== null)).toBe(true);
  // Gone as soon as it is right.
  await password.pressSequentially(" ouvre-toi vite");
  await expect(short).toHaveCount(0);
  await expect(password).not.toHaveAttribute("aria-invalid");

  await field(start, en.userName).fill("marguerite");
  for (const [typed, problem] of [
    ["manchesterunited", "Many people use this password, or nearly this one."],
    ["lilas lilas lilas lilas", "This says the same thing again and again."],
    ["marguerite2026!!", "This is mostly your user name."],
    ["qwertyuiop7890!!", "This is mostly simple sequences, such as qwerty, abcd or aaaa."],
    ["aaaabbbbccccdddd", "This is mostly simple sequences, such as qwerty, abcd or aaaa."],
  ] as const) {
    await password.fill(typed);
    await start.keyboard.press("Enter");
    await expect(start.getByText(problem)).toBeVisible();
    await expect(password).toBeFocused();
    await expect(password).toHaveValue(typed);
  }
  await expectStep(start, 3);
  await password.fill("a good password for me ");
  await start.clock.runFor(1500);
  // Kept as it is, and said: it could have been pasted along.
  await expect(start.getByText("It begins or ends with a space, which counts.")).toBeVisible();
  await expect(password).not.toHaveAttribute("aria-invalid");
});

test("a password is typed twice, and a mistake is told at the second", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 3);
  await field(start, en.userName).fill("léa");
  const [first, again] = [field(start, en.password), field(start, en.again)];
  const wrong = start.getByText("This is not the same password.");
  await first.fill(lilas.password);
  await start.keyboard.press("Enter");
  await expect(start.getByText("Type the same password again.")).toBeVisible();
  await expect(again).toBeFocused();
  // Not while it is being typed, but once the field is left.
  await again.pressSequentially("Creme");
  await expect(wrong).toHaveCount(0);
  await again.blur();
  await expect(wrong).toBeVisible();
  await expect(again).toHaveAttribute("aria-invalid", "true");
  await expect(first).not.toHaveAttribute("aria-invalid");
  await button(start, en.next).click();
  await expect(again).toBeFocused();
  await expect(wrong).toBeVisible();
  await expectStep(start, 3);

  // One eye shows both.
  const eye = start.getByRole("button", { name: "Show password" });
  await expect(eye).toHaveCount(1);
  await eye.click();
  for (const one of [first, again]) {
    await expect(one).toHaveAttribute("type", "text");
  }
  // Another keyboard writes the accents in another way, and it is the same password.
  await again.fill(lilas.password.normalize("NFD"));
  await expect(wrong).toHaveCount(0);
  await start.keyboard.press("Enter");
  await expectStep(start, 4);
  await button(start, en.back).click();
  await expect(again).not.toHaveValue("");
});

test("a space at an end of the password stops once, and is said", async ({ start, newServer }) => {
  await goTo(start, newServer, 3);
  await field(start, en.userName).fill("léa");
  const password = field(start, en.password);
  const stopped = start.getByText("It begins or ends with a space. If you mean it, continue.");
  for (const typed of ["a good password for me ", " a good password for me"]) {
    await choose(start, typed);
    await start.keyboard.press("Enter");
    await expect(stopped).toBeVisible();
    await expect(password).toBeFocused();
    await expectStep(start, 3);
  }
  // Without the space there is nothing to say.
  await choose(start, "a good password for me");
  await expect(stopped).toHaveCount(0);
  await start.keyboard.press("Enter");
  await expectStep(start, 4);
  await button(start, en.back).click();
  // Meant: the second time it goes on, with the password as it is.
  await choose(start, "a good password for me ");
  await button(start, en.next).click();
  await expect(stopped).toBeVisible();
  await button(start, en.next).click();
  await expectStep(start, 4);
  await create(start);
  await expect(heading(start)).toHaveText("Today");
  await start.getByRole("navigation").getByRole("link", { name: "Household" }).click();
  await button(start, "Sign out").click();
  await field(start, en.userName).fill("léa");
  await field(start, en.password).fill("a good password for me ");
  await button(start, "Sign in").click();
  await expect(heading(start)).toHaveText("Household");
});

test("a mistake about the password goes when what it is about changes", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 3);
  const [password, again] = [field(start, en.password), field(start, en.again)];
  await field(start, en.userName).fill("marguerite");
  await choose(start, "marguerite2026!!");
  await button(start, en.next).click();
  const mostly = start.getByText("This is mostly your user name.");
  await expect(mostly).toBeVisible();
  await field(start, en.userName).fill("léa");
  await expect(mostly).toHaveCount(0);
  await expect(password).not.toHaveAttribute("aria-invalid");

  await again.fill("something else");
  await password.fill(lilas.password);
  await button(start, en.next).click();
  await expect(again).toHaveAttribute("aria-invalid", "true");
  await password.fill("something else");
  await expect(again).not.toHaveAttribute("aria-invalid");
});

test("a name that is too long is told at once, with how long it may be", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 2);
  const long = start.getByText("Use at most 50 characters.");
  // The spaces around it go anyway.
  await field(start, en.household).fill(` ${"é".repeat(51)} `);
  await field(start, en.name).fill("a".repeat(51));
  for (const name of [en.household, en.name]) {
    await button(start, en.next).click();
    await expectStep(start, 2);
    await expect(field(start, name)).toBeFocused();
    await expect(long).toHaveCount(1);
    await field(start, name).fill(` ${"é".repeat(50)} `);
  }
  await button(start, en.next).click();
  await expectStep(start, 3);
  // The shared rules take the longest too.
  await field(start, en.userName).fill("léa");
  await choose(start, lilas.password);
  await button(start, en.next).click();
  await expectStep(start, 4);
});

test("the heading of a step says which one it is", async ({ start, newServer }) => {
  await expect(heading(start)).toHaveAccessibleDescription("Step 1 of 4");
  await goTo(start, newServer, 2);
  await expect(heading(start)).toBeFocused();
  await expect(heading(start)).toHaveAccessibleDescription("Step 2 of 4");
});

test("the address of the saved file ends with its step", async ({ start, newServer }) => {
  await start.evaluate(() => {
    const [make, end] = [URL.createObjectURL, URL.revokeObjectURL];
    const open = new Set<string>();
    Object.assign(window, { open_: open });
    URL.createObjectURL = (file: Blob) => {
      const address = make(file);
      open.add(address);
      return address;
    };
    URL.revokeObjectURL = (address) => {
      open.delete(address);
      end(address);
    };
  });
  const open = () => start.evaluate(() => (window as unknown as { open_: Set<string> }).open_.size);
  await goTo(start, newServer, 4);
  for (let time = 0; time < 2; time += 1) {
    await Promise.all([start.waitForEvent("download"), button(start, "Save as a file").click()]);
  }
  expect(await open()).toBeGreaterThan(0);
  await button(start, en.back).click();
  await expectStep(start, 3);
  expect(await open()).toBe(0);
});

test("without the list of common passwords nobody goes on, until it is there", async ({
  start,
  newServer,
}) => {
  await start.route("**/common-passwords-*.txt", (route) => route.abort());
  await goTo(start, newServer, 3);
  await field(start, en.userName).fill("marguerite");
  await choose(start, "manchesterunited");
  await button(start, en.next).click();
  await expect(said(start)).toContainText("A part of the app did not load.");
  await start.unroute("**/common-passwords-*.txt");
  await button(start, en.next).click();
  await expect(start.getByText("Many people use this password, or nearly this one.")).toBeVisible();
});

test("names that cannot be used are told where they were typed", async ({ start, newServer }) => {
  await goTo(start, newServer, 2);
  await button(start, en.next).click();
  await expect(field(start, en.household)).toBeFocused();
  await expect(start.getByText("Enter a name for the household.")).toBeVisible();
  await field(start, en.household).fill("Rue des Lilas");
  await start.keyboard.press("Enter");
  await expect(field(start, en.name)).toBeFocused();
  await expect(start.getByText("Enter your name.")).toBeVisible();
  // Only the shared rules know that a sign misleads, once they make the household.
  await field(start, en.name).fill("L\u202eéa");
  await start.keyboard.press("Enter");
  await field(start, en.userName).fill("l@éa");
  await choose(start, lilas.password);
  await start.keyboard.press("Enter");
  await expect(field(start, en.userName)).toBeFocused();
  await expect(start.getByText("Use only letters, digits and . _ or -.")).toBeVisible();
  await field(start, en.userName).fill("léa");
  await start.keyboard.press("Enter");
  await expectStep(start, 2);
  await expect(field(start, en.name)).toBeFocused();
  await expect(start.getByText("This name cannot be used.")).toBeVisible();
});

test("a password manager and a phone's keyboard know the fields", async ({ start, newServer }) => {
  await expect(field(start, en.code)).toHaveAttribute("autocomplete", "off");
  await goTo(start, newServer, 2);
  await expect(field(start, en.name)).toHaveAttribute("autocapitalize", "words");
  await field(start, en.household).fill(lilas.householdName);
  await field(start, en.name).fill(lilas.name);
  await button(start, en.next).click();
  await expect(field(start, en.userName)).toHaveAttribute("autocomplete", "username");
  await expect(field(start, en.password)).toHaveAttribute("autocomplete", "new-password");
  await expect(field(start, en.password)).toHaveAttribute("type", "password");
  await expect(field(start, en.again)).toHaveAttribute("autocomplete", "new-password");
  // All in one form, which is how a manager tells that they belong together.
  await expect(start.locator("form input")).toHaveCount(3);
  await expect(start.locator("form")).toHaveAttribute("method", "post");
});

test("the recovery code can be copied, saved and printed", async ({
  start,
  newServer,
  stranger,
}) => {
  await stranger.grantPermissions(["clipboard-read", "clipboard-write"], {
    origin: newServer.url,
  });
  await start.evaluate(() => {
    window.print = () => {
      document.documentElement.dataset.printed = "";
    };
  });
  await goTo(start, newServer, 4);
  const code = await shownCode(start);
  await button(start, "Copy").click();
  await expect(start.getByText("Copied.")).toBeVisible();
  await expect(start.getByText("It stays in the clipboard")).toBeVisible();
  expect(await start.evaluate(() => navigator.clipboard.readText())).toBe(code);

  const [file] = await Promise.all([
    start.waitForEvent("download"),
    button(start, "Save as a file").click(),
  ]);
  expect(file.suggestedFilename()).toBe("ritournelle-recovery-code.txt");
  const saved = await readFile(await file.path(), "utf8");
  expect(saved).toContain(code);
  expect(saved).toContain("Ritournelle");
  expect(saved).toContain(newServer.url);
  expect(saved).toContain(lilas.userName);
  expect(saved).not.toContain(lilas.password);

  await button(start, "Print").click();
  await expect(start.locator("html")).toHaveAttribute("data-printed", "");
  // On paper: the code and what it is for, dark on white, and nothing to press.
  await start.emulateMedia({ media: "print", colorScheme: "dark" });
  await expect(start.locator("[data-recovery-code]")).toBeVisible();
  await expect(start.getByRole("button")).toHaveCount(0);
  await expect(start.getByRole("link")).toHaveText(["Ritournelle"]);
  await expect(start.getByText(`For ${newServer.url}, user name ${lilas.userName}.`)).toBeVisible();
  await expect(start.locator("form")).toBeHidden();
  await expect(start.locator("body")).toHaveCSS("background-color", "rgb(255, 255, 255)");

  // Without the right to use the clipboard, it says so.
  await start.emulateMedia({ media: "screen" });
  await start.evaluate(() => {
    navigator.clipboard.writeText = () => Promise.reject(new DOMException("No."));
  });
  await button(start, "Copy").click();
  await expect(start.getByText("The browser did not copy it.")).toBeVisible();
});

test("the whole first start works with the keyboard alone", async ({ start, newServer }) => {
  /** Goes on with Tab until this has the focus. */
  const tabTo = async (name: string) => {
    for (let step = 0; step < 14; step += 1) {
      await start.keyboard.press("Tab");
      const label = await start.evaluate(() => {
        const on = document.activeElement as HTMLInputElement;
        return on.labels?.[0]?.textContent ?? on.textContent;
      });
      if (label === name) {
        return;
      }
    }
    throw new Error(`Tab does not lead to ${name}.`);
  };
  await tabTo(en.code);
  await start.keyboard.type(await newServer.code());
  await start.keyboard.press("Enter");
  await expectStep(start, 2);
  await tabTo(en.household);
  await start.keyboard.type(lilas.householdName);
  await tabTo(en.name);
  await start.keyboard.type(lilas.name);
  await tabTo(en.next);
  await start.keyboard.press("Enter");
  await expectStep(start, 3);
  await tabTo(en.userName);
  await start.keyboard.type(lilas.userName);
  await tabTo(en.password);
  await start.keyboard.type(lilas.password);
  await tabTo(en.again);
  await start.keyboard.type(lilas.password);
  await start.keyboard.press("Enter");
  await expectStep(start, 4);
  const lastFour = (await shownCode(start)).slice(-4);
  await tabTo(en.lastFour);
  await start.keyboard.type(lastFour);
  await tabTo(en.create);
  await start.keyboard.press("Space");
  await expect(heading(start)).toHaveText("Today");
});

/** What sticks out of the screen, and what is too small to press. */
function faults(page: Page) {
  return page.evaluate(() => {
    const found: string[] = [];
    const width = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth > width) {
      found.push("the page scrolls sideways");
    }
    for (const element of document.querySelectorAll("main *, header *")) {
      const box = element.getBoundingClientRect();
      if (element.checkVisibility() && (box.left < -0.5 || box.right > width + 0.5)) {
        found.push(`sticks out: ${element.textContent || element.tagName}`);
      }
      const control = element.matches("a, button, input, select, summary");
      if (control && element.checkVisibility() && (box.width < 44 || box.height < 44)) {
        found.push(`too small: ${element.textContent || element.tagName}`);
      }
    }
    return found;
  });
}

test("each step has no accessibility fault, and room on every screen", async ({
  start,
  newServer,
}) => {
  const check = async (step: number) => {
    for (const colorScheme of ["light", "dark"] as const) {
      await start.emulateMedia({ colorScheme });
      const { violations } = await new AxeBuilder({ page: start })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
        .analyze();
      expect.soft(violations, `step ${step}, ${colorScheme}`).toEqual([]);
    }
    for (const [width, size] of [
      [320, "100%"],
      [360, "200%"],
      [1280, "100%"],
    ] as const) {
      await start.setViewportSize({ width, height: 800 });
      await start.evaluate((size) => {
        document.documentElement.style.fontSize = size;
      }, size);
      expect.soft(await faults(start), `step ${step}, ${width} px, ${size}`).toEqual([]);
    }
  };
  await check(1);
  await goTo(start, newServer, 2);
  await check(2);
  await field(start, en.household).fill(lilas.householdName);
  await field(start, en.name).fill(lilas.name);
  await button(start, en.next).click();
  await expectStep(start, 3);
  await check(3);
  await field(start, en.userName).fill(lilas.userName);
  await choose(start, lilas.password);
  await button(start, en.next).click();
  await expectStep(start, 4);
  await check(4);
});

test("another tab that is signed out here does not end the first start", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 3);
  await start.evaluate(() => new BroadcastChannel("ritournelle").postMessage("signedOut"));
  await start.waitForTimeout(300);
  await expectStep(start, 3);
});

test("the browser's own Back goes back one step, and leaves from the first", async ({
  start,
  newServer,
}) => {
  await start.goto(`${newServer.url}/about`);
  await start.getByRole("link", { name: "Back to the setup" }).click();
  await goTo(start, newServer, 4);
  const code = await shownCode(start);
  // Nothing but the number of the step is in the history, and nothing in the address.
  expect(await start.evaluate(() => [history.state, location.href])).toEqual([
    { step: 4 },
    `${newServer.url}/`,
  ]);
  await start.goBack();
  await expectStep(start, 3);
  await expect(heading(start)).toBeFocused();
  await expect(field(start, en.password)).toHaveValue(lilas.password);
  await start.goBack();
  await expectStep(start, 2);
  await expect(field(start, en.household)).toHaveValue(lilas.householdName);
  // The page's own does the same, and the two agree.
  await button(start, en.next).click();
  await expectStep(start, 3);
  await button(start, en.next).click();
  await expectStep(start, 4);
  expect(await shownCode(start)).toBe(code);
  await button(start, en.back).click();
  await expectStep(start, 3);
  await start.goBack();
  await expectStep(start, 2);
  await start.goBack();
  await expectStep(start, 1);
  await start.goBack();
  await expect(heading(start)).toHaveText("About");
});

test("Back leaves the app as it was, once the household is there", async ({ start, newServer }) => {
  await start.goto(`${newServer.url}/about`);
  await start.getByRole("link", { name: "Back to the setup" }).click();
  await goTo(start, newServer, 4);
  await create(start);
  await expect(heading(start)).toHaveText("Today");
  await start.waitForTimeout(300);
  await start.goBack();
  await expect(heading(start)).toHaveText("About");
});

test("Forward and a page that is loaded again lead to no step that was not reached", async ({
  start,
  newServer,
}) => {
  await goTo(start, newServer, 3);
  await start.goBack();
  await expectStep(start, 2);
  await start.goForward();
  await start.waitForTimeout(300);
  await expectStep(start, 2);
  await button(start, en.next).click();
  await expectStep(start, 3);
  await start.reload();
  await expectStep(start, 1);
  await expect(field(start, en.code)).toHaveValue("");
  await goTo(start, newServer, 2);
  await start.goBack();
  await expectStep(start, 1);
});

test("Back waits while something is being done", async ({ start, newServer }) => {
  await goTo(start, newServer, 2);
  await start.goBack();
  await expectStep(start, 1);
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  newServer.put(async (asked, forward) => {
    await (asks("POST", "/api/setup")(asked) && held);
    return forward();
  });
  await goTo(start, newServer, 4);
  await create(start);
  await expect(said(start)).toHaveText("Creating your household…");
  await start.goBack();
  await start.waitForTimeout(300);
  await expectStep(start, 4);
  release();
  await expect(heading(start)).toHaveText("Today");
});

test("a look at another page changes nothing of the steps", async ({ start, newServer }) => {
  await goTo(start, newServer, 3);
  await start.getByRole("link", { name: "About" }).click();
  await expect(heading(start)).toHaveText("About");
  await start.goBack();
  await expectStep(start, 3);
  await start.getByRole("link", { name: "About" }).click();
  await start.getByRole("link", { name: "Back to the setup" }).click();
  await expectStep(start, 3);
  await button(start, en.back).click();
  await expectStep(start, 2);
  await button(start, en.back).click();
  await expectStep(start, 1);
});

for (const viewport of [phone, computer]) {
  test(`fields and lists have the same distance, ${viewport.width} px`, async ({
    start,
    newServer,
  }) => {
    await start.setViewportSize(viewport);
    /** From the lower edge of each field or list to the label of the next. */
    const gaps = () =>
      start.locator("form").evaluate((form) => {
        const labels = [...form.querySelectorAll("label")];
        const fields = labels.map((label) => label.control as HTMLElement);
        return labels.slice(1).map((label, at) => {
          const above = (fields[at] as HTMLElement).getBoundingClientRect().bottom;
          return Math.round(label.getBoundingClientRect().top - above);
        });
      });
    await goTo(start, newServer, 2);
    const [first, ...others] = await gaps();
    expect(others).toEqual([first, first]);
    await field(start, en.household).fill(lilas.householdName);
    await field(start, en.name).fill(lilas.name);
    await button(start, en.next).click();
    await expectStep(start, 3);
    expect(await gaps()).toEqual([first, first]);
  });
}

test("the sentence of a mistake keeps its distance from the button", async ({
  start,
  newServer,
}) => {
  const distance = () =>
    start.locator("form").evaluate((form) => {
      const said = form.querySelector("[aria-invalid]")?.getAttribute("aria-describedby") ?? "";
      const words = document.createRange();
      words.selectNodeContents(document.getElementById(said) as HTMLElement);
      const button = form.querySelector("[type=submit]") as HTMLElement;
      return button.getBoundingClientRect().top - words.getBoundingClientRect().bottom;
    });
  await button(start, en.next).click();
  await expect(start.locator("[aria-invalid]")).toHaveCount(1);
  expect(await distance()).toBeGreaterThanOrEqual(12);
  await goTo(start, newServer, 4);
  await button(start, en.create).click();
  await expect(start.locator("[aria-invalid]")).toHaveCount(1);
  expect(await distance()).toBeGreaterThanOrEqual(12);
});
