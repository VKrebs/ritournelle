import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { type TestContext, test } from "node:test";
import { keptFiles } from "./kept-files.ts";

/** A folder like `dist`, with these files, removed after the test. */
function built(t: TestContext, files: Record<string, string>): string {
  const folder = mkdtempSync(join(tmpdir(), "ritournelle-kept-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  for (const [name, content] of Object.entries(files)) {
    mkdirSync(dirname(join(folder, name)), { recursive: true });
    writeFileSync(join(folder, name), content);
  }
  return folder;
}

const urls = (folder: string) => keptFiles(folder).files.map((file) => file.url);

test("every file is kept, but the worker and what few devices need", (t) => {
  const folder = built(t, {
    "index.html": "page",
    "display.js": "display",
    "service-worker.js": "worker",
    "icons/icon-192.png": "icon",
    "assets/fr-1a2b.js": "french",
    "assets/common-passwords-1a2b.txt": "common passwords",
    "assets/common-passwords-1a2b.js": "what loads them",
    "assets/inter-latin-wght-normal-1a.woff2": "latin",
    "assets/inter-latin-ext-wght-normal-1a.woff2": "latin-ext",
    "assets/inter-extra-wght-normal-1a.woff2": "extra",
    "assets/caveat-cyrillic-wght-normal-1a.woff2": "cyrillic",
  });
  assert.deepEqual(urls(folder), [
    "/assets/common-passwords-1a2b.js",
    "/assets/fr-1a2b.js",
    "/assets/inter-latin-wght-normal-1a.woff2",
    "/display.js",
    "/icons/icon-192.png",
    "/index.html",
  ]);
});

test("each file comes with what its content must be", (t) => {
  const [file] = keptFiles(built(t, { "index.html": "page" })).files;
  const digest = createHash("sha256").update("page").digest("base64");
  assert.equal(file?.integrity, `sha256-${digest}`);
});

test("the version changes with the content of a kept file, and only then", (t) => {
  const version = (files: Record<string, string>) => keptFiles(built(t, files)).version;
  const one = version({ "index.html": "page", "display.js": "one" });
  assert.equal(version({ "display.js": "one", "index.html": "page" }), one);
  assert.equal(
    version({ "index.html": "page", "display.js": "one", "service-worker.js": "x" }),
    one,
  );
  assert.notEqual(version({ "index.html": "page", "display.js": "two" }), one);
  assert.notEqual(version({ "index.html": "page", "other.js": "one" }), one);
});
