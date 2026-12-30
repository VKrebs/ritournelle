// The published test values of the building blocks, checked in WebAssembly as browsers run it.
// `cargo xtask check` builds this variant of the shared rules, which is never part of the app.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./signed-in.ts";

const built = join(import.meta.dirname, "..", "..", "target", "vectors", "pkg");

test("the browser reproduces the published test values", async ({ page }) => {
  expect(existsSync(built), "Run `cargo xtask check`, which builds what this test loads.").toBe(
    true,
  );
  // Served beside the app, so that the app's content security policy applies.
  await page.route("**/vectors/*", (route) => {
    const file = new URL(route.request().url()).pathname.split("/").pop() ?? "";
    const contentType = file.endsWith(".wasm") ? "application/wasm" : "text/javascript";
    return route.fulfill({ body: readFileSync(join(built, file)), contentType });
  });
  const blocked: string[] = [];
  page.on("console", (message) => {
    if (message.text().includes("Content Security Policy")) {
      blocked.push(message.text());
    }
  });
  await page.goto("/about");

  const { results, done, times } = await page.evaluate(async () => {
    // A variable, as the file exists only after the build.
    const address = "/vectors/ritournelle_core.js";
    const rules = await import(/* @vite-ignore */ address);
    await rules.default();
    const results: string[] = rules.check_vectors();
    const keys = new rules.Timed();
    const done: boolean[] = [];
    /** The mean time of one run, in milliseconds. */
    const time = (runs: number, run: () => boolean) => {
      const start = performance.now();
      for (let count = 0; count < runs; count += 1) {
        done.push(run());
      }
      return Math.round(((performance.now() - start) / runs) * 10) / 10;
    };
    const times = {
      "stretching a password with 65536 KiB and 3 passes": time(1, rules.stretch_as_for_a_password),
      "one signature and its check": time(20, () => keys.sign_and_verify()),
      "one lock and its opening": time(20, () => keys.lock_and_unlock()),
    };
    return { results, done, times };
  });

  expect(results).toEqual([
    "XChaCha20-Poly1305: ok",
    "Argon2id: ok",
    "HKDF-SHA-256: ok",
    "Ed25519, test 1: ok",
    "Ed25519, test 2: ok",
    "Ed25519, test 3: ok",
    "ML-DSA-65: ok",
    "HPKE, X-Wing: ok",
    "sealing, signing and locking with real randomness: ok",
  ]);
  expect(done).not.toContain(false);
  expect(blocked).toEqual([]);
  // Said, not judged: it depends on the machine.
  for (const [what, milliseconds] of Object.entries(times)) {
    const taken = `${what} took ${milliseconds} ms`;
    test.info().annotations.push({ type: "time", description: taken });
    console.log(taken);
  }
});
