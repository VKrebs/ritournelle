import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./signed-in.ts";

const top = join(import.meta.dirname, "..", "..");
const program = join(
  top,
  "target",
  "release",
  process.platform === "win32" ? "ritournelle.exe" : "ritournelle",
);

// These tests look for words. The version is on About.
test.use({ locale: "en-US" });

test("the page gives the same version as the server program", async ({ page }) => {
  const native = execFileSync(program, ["--version"], { encoding: "utf8" }).trim();
  await page.goto("/about");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("About");
  await expect(page.getByTestId("core-version")).toHaveText(
    native.replace("ritournelle", "Version"),
  );
});

test("the page is whole when the shared rules cannot load", async ({ page }) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/about");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("About");
  await expect(page.getByTestId("core-version")).toHaveText(/^Version \d/);
});

test("the page is whole when the shared rules are broken", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route("**/*.wasm", (route) =>
    route.fulfill({ body: "not a program", contentType: "application/wasm" }),
  );
  await page.goto("/about");
  await expect(page.getByTestId("core-version")).toHaveText(/^Version \d/);
  expect(errors).toEqual([]);
});
