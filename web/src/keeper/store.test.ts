import assert from "node:assert/strict";
import { test } from "node:test";
import * as store from "./store.ts";

type Use = "open" | "get" | "put" | "delete";

/** As much of IndexedDB as is used, which refuses what it is told to. */
function database(refused: Use[] = []) {
  const held = new Map<string, unknown>();
  let made = false;
  const later = (run: () => void) => queueMicrotask(run);
  const transaction = () => {
    const running = {
      error: null as Error | null,
      oncomplete: () => {},
      onabort: () => {},
      objectStore: () => objects,
    };
    const ask = (use: Use, run: () => unknown) => {
      const asked = { result: undefined as unknown };
      later(() => {
        if (refused.includes(use)) {
          running.error = new Error("Refused.");
          running.onabort();
        } else {
          asked.result = run();
          running.oncomplete();
        }
      });
      return asked;
    };
    const objects = {
      get: (key: string) => ask("get", () => held.get(key)),
      put: (value: unknown, key: string) => ask("put", () => held.set(key, value)),
      delete: (key: string) => ask("delete", () => held.delete(key)),
    };
    return running;
  };
  const indexedDB = {
    open: () => {
      const result = { createObjectStore: () => (made = true), transaction, close: () => {} };
      const opening = {
        result,
        error: new Error("Refused."),
        onupgradeneeded: () => {},
        onsuccess: () => {},
        onerror: () => {},
      };
      later(() => {
        if (refused.includes("open")) {
          opening.onerror();
          return;
        }
        if (!made) {
          opening.onupgradeneeded();
        }
        opening.onsuccess();
      });
      return opening;
    },
  };
  Object.assign(globalThis, { indexedDB });
  store.trustStorage();
  return held;
}

const one = new Uint8Array([1]);
const two = new Uint8Array([2]);

test("what is written is read, until it is deleted", async () => {
  const held = database();
  assert.equal(await store.read(), null);
  await store.write(one);
  await store.write(two);
  assert.deepEqual(await store.read(), two);
  assert.equal(held.size, 1);
  assert.equal(await store.remove(), true);
  assert.equal(await store.read(), null);
  assert.equal(held.size, 0);
});

test("what the browser refuses to write lasts as long as the page", async () => {
  for (const refused of ["open", "put"] as const) {
    const held = database([refused]);
    await store.write(one);
    assert.deepEqual(await store.read(), one, refused);
    assert.equal(held.size, 0);
    assert.equal(await store.remove(), true);
    assert.equal(await store.read(), null, refused);
  }
});

test("what the browser refuses to delete is not read again, and that is told", async () => {
  const held = database(["delete"]);
  await store.write(one);
  assert.equal(await store.remove(), false);
  assert.equal(await store.read(), null);
  assert.equal(held.size, 1);
  // Someone signs in again.
  await store.write(two);
  assert.deepEqual(await store.read(), two);
});

test("a storage that cannot be read holds nothing", async () => {
  for (const refused of ["open", "get"] as const) {
    database([refused]);
    assert.equal(await store.read(), null, refused);
  }
  Object.assign(globalThis, { indexedDB: undefined });
  assert.equal(await store.read(), null);
});

test("after a change in another tab, the storage has the last word", async () => {
  database(["put"]);
  await store.write(one);
  store.trustStorage();
  assert.equal(await store.read(), null);
});

test("what is there but is no list of bytes counts as nothing", async () => {
  const held = database();
  await store.write(one);
  for (const key of held.keys()) {
    held.set(key, "something else");
  }
  assert.equal(await store.read(), null);
});
