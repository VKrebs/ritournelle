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

test("the browser gives the same version as the server program", async ({ page }) => {
  const native = execFileSync(program, ["--version"], { encoding: "utf8" }).trim();
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ritournelle");
  await expect(page.getByTestId("core-version")).toHaveText(native.replace("ritournelle ", ""));
});

test("the page is not blank when the shared rules cannot load", async ({ page }) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ritournelle");
  await expect(page.getByTestId("core-version")).toHaveText("unavailable");
});
