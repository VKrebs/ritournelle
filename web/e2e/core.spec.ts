import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

const top = join(import.meta.dirname, "..", "..");
const program = join(
  top,
  "target",
  "release",
  process.platform === "win32" ? "ritournelle.exe" : "ritournelle",
);

// These tests look for words. The version is on About.
test.use({ locale: "en-US" });

test("the browser gives the same version as the server program", async ({ page }) => {
  const native = execFileSync(program, ["--version"], { encoding: "utf8" }).trim();
  await page.goto("/about");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("About");
  await expect(page.getByTestId("core-version")).toHaveText(
    native.replace("ritournelle", "Version"),
  );
});

test("the page is not blank when the shared rules cannot load", async ({ page }) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/about");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("About");
  await expect(page.getByTestId("core-version")).toHaveText("The version is not available.");
});

// A WebAssembly module that loads, with the functions that the page calls, but whose `version`
// stops with an error.
const failingRules = Buffer.from([
  ...[0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00],
  // One type, without parameters or results, and two functions of it.
  ...[0x01, 0x04, 0x01, 0x60, 0x00, 0x00],
  ...[0x03, 0x03, 0x02, 0x00, 0x00],
  // Three exports: the name's length, the name, "a function", its number.
  ...[0x07, 0x30, 0x03],
  ...[16, ...Buffer.from("__wbindgen_start"), 0x00, 0x00],
  ...[15, ...Buffer.from("__wbindgen_free"), 0x00, 0x00],
  ...[7, ...Buffer.from("version"), 0x00, 0x01],
  // The bodies: empty, then `unreachable`.
  ...[0x0a, 0x08, 0x02, 0x02, 0x00, 0x0b, 0x03, 0x00, 0x00, 0x0b],
]);

test("the page says so when the loaded rules fail", async ({ page }) => {
  await page.route("**/*.wasm", (route) =>
    route.fulfill({ body: failingRules, contentType: "application/wasm" }),
  );
  const errors: string[] = [];
  page.on("console", (message) => errors.push(message.text()));
  await page.goto("/about");
  await expect(page.getByTestId("core-version")).toHaveText("The version is not available.");
  // Loading worked, and it is the call that failed: `unreachable` ran.
  expect(errors.join("\n")).toContain("unreachable");
});
