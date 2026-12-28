import { expect, test } from "@playwright/test";
import { screenList } from "../src/screen-list.ts";

test("the page contacts only its own server, and nothing is blocked", async ({ page }) => {
  const hosts = new Set<string>();
  page.on("request", (request) => hosts.add(new URL(request.url()).host));
  const blocked: string[] = [];
  page.on("console", (message) => {
    if (message.text().includes("Content Security Policy")) {
      blocked.push(message.text());
    }
  });
  for (const { path } of screenList) {
    await page.goto(path, { waitUntil: "networkidle" });
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  }
  // The shared rules are the last thing About loads.
  await page.goto("/about");
  await expect(page.getByTestId("core-version")).toHaveText(/^Version \d/);
  expect([...hosts]).toEqual(["localhost:4179"]);
  expect(blocked).toEqual([]);
});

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

test.describe("with the service worker", () => {
  test.use({ serviceWorkers: "allow" });

  test("the worker too contacts only this server", async ({ page, context }) => {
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
        page.evaluate(async () => (await navigator.serviceWorker.getRegistration())?.active?.state),
      )
      .toBe("activated");
    for (const { path } of screenList) {
      await page.goto(path, { waitUntil: "networkidle" });
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    }
    expect(byWorker).toBeGreaterThan(0);
    expect([...hosts]).toEqual(["localhost:4179"]);
    expect(blocked).toEqual([]);
  });
});
