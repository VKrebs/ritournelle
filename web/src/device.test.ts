import assert from "node:assert/strict";
import { test } from "node:test";
import { followOtherTabs, keep, kept } from "./device.ts";

/** A storage that refuses what it is told to. */
function storage(refused: ("getItem" | "setItem" | "removeItem")[] = []) {
  const held = new Map<string, string>();
  const refuse = (use: "getItem" | "setItem" | "removeItem") => {
    if (refused.includes(use)) {
      throw new Error("Refused.");
    }
  };
  const localStorage = {
    getItem: (name: string) => {
      refuse("getItem");
      return held.get(name) ?? null;
    },
    setItem: (name: string, value: string) => {
      refuse("setItem");
      held.set(name, value);
    },
    removeItem: (name: string) => {
      refuse("removeItem");
      held.delete(name);
    },
  };
  Object.assign(globalThis, { window: { localStorage } });
  return held;
}

test("a value is kept under a name of the product", () => {
  const held = storage();
  keep("first", "one");
  assert.equal(kept("first"), "one");
  assert.deepEqual([...held], [["ritournelle.first", "one"]]);
  keep("first", null);
  assert.equal(kept("first"), null);
  assert.equal(held.size, 0);
});

test("what another tab keeps is seen", () => {
  const held = storage();
  keep("second", "one");
  held.set("ritournelle.second", "two");
  assert.equal(kept("second"), "two");
});

test("what is refused lasts for the visit", () => {
  const held = storage(["setItem", "removeItem"]);
  held.set("ritournelle.third", "old");
  keep("third", "new");
  assert.equal(kept("third"), "new");
  keep("third", null);
  assert.equal(kept("third"), null);
});

test("nothing is thrown when the storage itself cannot be had", () => {
  Object.assign(globalThis, {
    window: {
      get localStorage(): never {
        throw new Error("Refused.");
      },
    },
  });
  assert.equal(kept("fourth"), null);
  keep("fourth", "one");
  assert.equal(kept("fourth"), "one");
});

test("what was refused is forgotten when another tab changes it", () => {
  const held = storage(["setItem"]);
  const window = new EventTarget();
  Object.assign(window, globalThis.window);
  Object.assign(globalThis, { window });
  const change = (key: string | null) =>
    window.dispatchEvent(Object.assign(new Event("storage"), { key }));
  let told = 0;
  followOtherTabs(() => {
    told += 1;
  });
  keep("fifth", "mine");
  keep("sixth", "mine");
  held.set("ritournelle.fifth", "theirs");
  change("fifth");
  change("ritournelle.other");
  assert.equal(kept("fifth"), "mine");
  change("ritournelle.fifth");
  assert.equal(kept("fifth"), "theirs");
  assert.equal(kept("sixth"), "mine");
  // The whole storage was emptied.
  change(null);
  assert.equal(kept("sixth"), null);
  assert.equal(told, 4);
});
