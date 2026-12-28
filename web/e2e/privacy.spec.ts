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
  // The shared rules are the last thing Household loads.
  await page.goto("/household");
  await expect(page.getByTestId("core-version")).toHaveText(/^\d/);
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
