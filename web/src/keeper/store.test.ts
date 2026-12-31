import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { Failed } from "./messages.ts";
import * as store from "./store.ts";

type Use = "open" | "get" | "put" | "delete";

/** What the browser holds, and what it refuses at the moment. */
let held = new Map<string, unknown>();
let refused: Use[] = [];

/** As much of IndexedDB as is used. A transaction does all that it was asked, or nothing. */
function transaction() {
  const before = new Map(held);
  const waiting: (() => void)[] = [];
  const running = {
    error: null as Error | null,
    oncomplete: () => {},
    onabort: () => {},
    abort: () => {},
    objectStore: () => objects,
  };
  const ask = (use: Use, run: () => unknown) => {
    const asked = { result: undefined as unknown, onsuccess: () => {} };
    waiting.push(() => {
      if (refused.includes(use)) {
        throw new Error("Refused.");
      }
      asked.result = run();
      asked.onsuccess();
    });
    return asked;
  };
  const objects = {
    get: (key: string) => ask("get", () => held.get(key)),
    put: (value: unknown, key: string) => ask("put", () => held.set(key, value)),
    delete: (key: string) => ask("delete", () => held.delete(key)),
  };
  setTimeout(() => {
    try {
      for (let next = waiting.shift(); next !== undefined; next = waiting.shift()) {
        next();
      }
      running.oncomplete();
    } catch (error) {
      held = before;
      running.error = error as Error;
      running.onabort();
    }
  });
  return running;
}

const indexedDB = {
  open: () => {
    const opening = {
      result: { createObjectStore: () => {}, transaction, close: () => {} },
      error: new Error("Refused."),
      onupgradeneeded: () => {},
      onsuccess: () => {},
      onerror: () => {},
    };
    setTimeout(() => (refused.includes("open") ? opening.onerror() : opening.onsuccess()));
    return opening;
  },
};

const everything: Use[] = ["open", "get", "put", "delete"];
const [one, two] = [1, 2].map((number) => ({
  kept: new Uint8Array([number]),
  known: new Uint8Array([10 * number]),
})) as [store.Remembered, store.Remembered];

/** What is read now, without the place that `write` asks for. */
const read = async () => {
  const { kept, known } = await store.read();
  return { kept, known };
};
/** Writes as a step does that began just now. */
const write = async (what: store.Remembered) => store.write(what, (await store.read()).since);

beforeEach(async () => {
  held = new Map();
  refused = [];
  Object.assign(globalThis, { indexedDB });
  // Nothing is left of the test before.
  await write(one);
  await store.remove();
  held = new Map();
});

test("what is written is read, until it is removed, and what was known stays", async () => {
  assert.deepEqual(await read(), { kept: null, known: null });
  assert.equal(await write(one), true);
  assert.equal(await write(two), true);
  assert.deepEqual(await read(), two);
  assert.equal(await store.remove(), "nothing");
  assert.deepEqual(await read(), { kept: null, known: two.known });
  assert.equal(
    [...held.values()].some((value) => value === two.kept),
    false,
  );
});

test("a step that began before a removal writes nothing after it", async () => {
  await write(one);
  const { since } = await store.read();
  // By another tab, of which this one heard nothing.
  held.delete("member");
  held.set("removals", Number(held.get("removals") ?? 0) + 1);
  assert.equal(await store.write(two, since), false);
  assert.deepEqual(await read(), { kept: null, known: one.known });
  assert.equal(await write(two), true);

  const own = (await store.read()).since;
  await store.remove();
  assert.equal(await store.write(one, own), false);
  assert.equal((await read()).kept, null);
});

test("what the browser refuses to write lasts as long as the page", async () => {
  refused = ["put"];
  assert.equal(await write(one), true);
  assert.deepEqual(await read(), one);
  assert.equal(held.size, 0);
  // Nothing was ever there, which a look shows.
  refused = ["put", "delete"];
  assert.equal(await store.remove(), "nothing");
  assert.equal((await read()).kept, null);
});

test("a removal is not said to be done while keys may be there", async () => {
  await write(one);
  refused = ["delete"];
  assert.equal(await store.remove(), "keys");
  // So nobody is told that nobody is signed in.
  assert.deepEqual((await read()).kept, one.kept);

  // Not even if the last keys were never taken, as those before them were.
  refused = ["put", "delete"];
  await write(two);
  assert.deepEqual((await read()).kept, two.kept);
  assert.equal(await store.remove(), "keys");

  // Nothing answers any more, but this worker has seen the keys.
  refused = everything;
  assert.equal(await store.remove(), "keys");
  await assert.rejects(store.read(), Failed);
  refused = [];
  assert.equal(await store.remove(), "nothing");
});

test("a full storage still lets go of the keys", async () => {
  await write(one);
  refused = ["put"];
  assert.equal(await store.remove(), "nothing");
  assert.deepEqual(await read(), { kept: null, known: one.known });
});

test("a removal in a storage that never answered is not known to be done", async () => {
  refused = everything;
  assert.equal(await store.remove(), "unknown");
  // What this worker held is gone in any case, so another person can sign in for the visit.
  assert.equal((await read()).kept, null);
});

test("a storage that cannot be read is not taken for an empty one", async () => {
  await write(one);
  for (const use of ["open", "get"] as const) {
    refused = [use];
    await assert.rejects(store.read(), (error) => {
      return error instanceof Failed && error.failure === "failed";
    });
  }
  refused = [];
  assert.deepEqual(await read(), one);
});

test("a browser without any storage holds nothing but for the visit", async () => {
  Object.assign(globalThis, { indexedDB: undefined });
  assert.deepEqual(await read(), { kept: null, known: null });
  assert.equal(await write(one), true);
  assert.deepEqual(await read(), one);
  assert.equal(await store.remove(), "nothing");
  assert.deepEqual(await read(), { kept: null, known: one.known });
});

test("what lasts for the visit goes when another tab signs out", async () => {
  Object.assign(globalThis, { indexedDB: undefined });
  await write(one);
  const { since } = await store.read();
  store.signedOutElsewhere();
  assert.equal((await read()).kept, null);
  // Nor does a step bring it back that had begun before.
  assert.equal(await store.write(two, since), false);
  assert.equal((await read()).kept, null);
});

test("a storage that never answers does not hold up anyone for ever", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  Object.assign(globalThis, { indexedDB: { open: () => ({}) } });
  const reading = store.read();
  t.mock.timers.tick(10_000);
  await assert.rejects(reading, Failed);
});

test("what is there but is no list of bytes counts as nothing", async () => {
  await write(one);
  held.set("member", "something else");
  held.set("known", 7);
  assert.deepEqual(await read(), { kept: null, known: null });
});
