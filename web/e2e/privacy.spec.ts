import { expect, type Page } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";
import { test } from "./signed-in.ts";

/** Opens a screen, and waits until it has asked for what it shows: its heading and typefaces. */
async function open(page: Page, path: string) {
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

for (const signedIn of [true, false]) {
  test.describe(signedIn ? "signed in" : "signed out", () => {
    test.use({ signedIn });

    test("the page contacts only its own server, and nothing is blocked", async ({
      page,
      baseURL,
    }) => {
      const hosts = new Set<string>();
      page.on("request", (request) => hosts.add(new URL(request.url()).host));
      const blocked: string[] = [];
      page.on("console", (message) => {
        if (message.text().includes("Content Security Policy")) {
          blocked.push(message.text());
        }
      });
      for (const { path } of screenList) {
        await open(page, path);
      }
      await page.goto("/");
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(
        signedIn ? "Today" : "Welcome back",
      );
      // The shared rules are the last thing that a page loads.
      const rules = page.waitForResponse("**/*.wasm");
      await page.goto("/about");
      expect((await rules).ok()).toBe(true);
      expect([...hosts]).toEqual([new URL(baseURL ?? "").host]);
      expect(blocked).toEqual([]);
    });
  });
}

test("the browser refuses to contact another server", async ({ page }) => {
  await page.goto("/");
  // The event names the rule that refused, so that a machine without a network does not pass.
  const directive = await page.evaluate(
    () =>
      new Promise<string>((resolve) => {
        document.addEventListener("securitypolicyviolation", (event) => {
          resolve(event.effectiveDirective);
        });
        fetch("https://example.org/").then(
          () => resolve("the request was allowed"),
          // The event comes right after the refusal, if the policy made it.
          () => setTimeout(() => resolve("no rule refused the request"), 1000),
        );
      }),
  );
  expect(directive).toBe("connect-src");
});

test("only the file of the chosen language is asked for, and nothing about the country", async ({
  page,
}) => {
  const asked: string[] = [];
  page.on("request", (request) => asked.push(new URL(request.url()).pathname));
  // The example below shows the day.
  await page.clock.setFixedTime(new Date("2026-12-28T09:00:00"));
  await open(page, "/household");
  await expect(page.getByRole("main")).toContainText("Rue des Lilas");
  // The French texts have a file of their own, named after them.
  const french = () => asked.filter((path) => /\/fr-[^/]*\.js$/.test(path));
  expect(french()).toEqual([]);
  const before = asked.length;
  await page.getByRole("combobox", { name: "Country" }).selectOption("FR");
  await expect(page.getByText(/Weeks start on/)).toContainText("28/12/");
  expect(asked.slice(before)).toEqual([]);
  await page.getByRole("radio", { name: "Français" }).check();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Foyer");
  expect(french()).toHaveLength(1);
  expect(asked.slice(before)).toEqual(french());
});

for (const signedIn of [true, false]) {
  test.describe(`with the service worker, ${signedIn ? "signed in" : "signed out"}`, () => {
    test.use({ serviceWorkers: "allow", signedIn });

    test("the worker too contacts only this server", async ({ page, context, baseURL }) => {
      const hosts = new Set<string>();
      let byWorker = 0;
      context.on("request", (request) => {
        hosts.add(new URL(request.url()).host);
        byWorker += request.serviceWorker() === null ? 0 : 1;
      });
      const blocked: string[] = [];
      context.on("console", (message) => {
        if (message.text().includes("Content Security Policy")) {
          blocked.push(message.text());
        }
      });
      await page.goto("/");
      await expect
        .poll(() =>
          page.evaluate(
            async () => (await navigator.serviceWorker.getRegistration())?.active?.state,
          ),
        )
        .toBe("activated");
      for (const { path } of screenList) {
        await open(page, path);
      }
      expect(byWorker).toBeGreaterThan(0);
      expect([...hosts]).toEqual([new URL(baseURL ?? "").host]);
      expect(blocked).toEqual([]);
    });
  });
}
