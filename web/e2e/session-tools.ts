// What the tests of signing in and out share: the parts of the screen, and what the server is asked.
import type { BrowserContext, Page } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import { type Answers, answerInstead } from "./fake-keeper.ts";
import type { Asked, Server } from "./households.ts";

export const phone = { width: 390, height: 844 };
export const computer = { width: 1280, height: 800 };

export const heading = (page: Page) => page.getByRole("heading", { level: 1 });
export const userName = (page: Page) => page.getByRole("textbox", { name: "User name" });
export const password = (page: Page) => page.getByLabel("Password", { exact: true });
export const submit = (page: Page) => page.getByRole("button", { name: "Sign in", exact: true });
/** What is said under the button, which a screen reader says too. */
export const said = (page: Page) => page.locator("form").getByRole("status").last();
export const problem = (page: Page) => page.getByRole("region", { name: "Warning" });

export async function fillIn(page: Page, name: string, secret: string) {
  await userName(page).fill(name);
  await password(page).fill(secret);
}

/** Opens an address in a browser that was never here. */
export async function openAt(stranger: BrowserContext, server: Server, path = "/"): Promise<Page> {
  const page = await stranger.newPage();
  await page.goto(server.url + path);
  return page;
}

export const asks = (method: string, path: string) => (asked: Asked) =>
  asked.method === method && asked.path === path;
export const asksSession = asks("GET", "/api/session");
export const asksHousehold = asks("GET", "/api/household");
export const signsIn = asks("POST", "/api/session");

/** The browser says that the page is looked at again. */
export const lookAgain = (page: Page) =>
  page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));

/** Notes every heading and message that was on the screen, from the first drawing on. */
export async function noteScreens(page: Page) {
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
export function gate() {
  let release = () => {};
  const open = new Promise<void>((resolve) => (release = resolve));
  return { open, release: () => release() };
}

export const home: Household = {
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
export const older = "The server has an older state of your household than this browser knows.";

export const fakes = (page: Page, answers: Answers) =>
  answerInstead(page, { state: "signedIn", open: home, ...answers });

/** What opens the household, if the browser still keeps it, and all of its `localStorage`. */
export function leftBehind(page: Page) {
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

/** Runs this in the worker of the app before anything of its own, until it is given up. */
export async function changeWorker(page: Page, code: string) {
  const file = "**/assets/worker-*.js";
  await page.route(file, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, body: `${code}\n${await answer.text()}` });
  });
  return () => page.unroute(file);
}

export const long = "This takes longer than usual. If this app is open in other tabs, close them.";

/** Every wait of the worker is ten times shorter, so that a test sees its end. */
export const impatient = `
  const whole = AbortSignal.timeout.bind(AbortSignal);
  AbortSignal.timeout = (milliseconds) => whole(milliseconds / 10);`;

/** So many milliseconds. */
export const wait = (milliseconds: number) =>
  new Promise((resolve) => setTimeout(resolve, milliseconds));
