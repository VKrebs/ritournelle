// What the device keeps for its member, in the browser's storage, and what it remembers of the
// household when that is gone. Both are lists of bytes, as `crates/core/src/keeper.rs` gives them.
//
// The storage can refuse anything at any time. Whatever it does, nobody is told that their keys are
// gone while they may be there, and what it does not take lasts for the visit.
import { Failed } from "./messages.ts";

const databaseName = "ritournelle";
const storeName = "kept";
/** Whoever reads this can do all that the member can. */
const keptKey = "member";
/** Which household this was and how far its list went. It is no secret, and outlives the keys. */
const knownKey = "known";
/** How often the keys were removed. */
const removalsKey = "removals";

/** Longer than this, and the storage counts as one that refuses. */
const patience = 5_000;

export type Remembered = { kept: Uint8Array; known: Uint8Array };

/**
 * When a step began: how often the keys had been removed by then, as the storage says, or `null` if
 * it could not say, and as this worker heard.
 */
export type Since = { stored: number | null; heard: number };

/** What the storage did not take. It lasts as long as this worker. */
let visit: { kept: Uint8Array | null; known: Uint8Array | null; stored: number | null } | undefined;
/** How often the keys were removed, by this worker or by another tab that told it. */
let heard = 0;
/** Whether the storage had keys when it last answered. */
let seen = false;

/** Does something as a whole, or not at all, and gives what `ask` says once that is done. */
function use<T>(mode: IDBTransactionMode, ask: (store: IDBObjectStore) => () => T): Promise<T> {
  return new Promise((resolve, reject) => {
    let over = false;
    let stop = () => {};
    const timer = setTimeout(() => {
      over = true;
      stop();
      reject(new Error("The storage does not answer."));
    }, patience);
    const end = (settle: () => void) => {
      clearTimeout(timer);
      settle();
    };
    const opening = indexedDB.open(databaseName, 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore(storeName);
    opening.onerror = () => end(() => reject(opening.error));
    opening.onsuccess = () => {
      const database = opening.result;
      try {
        if (!over) {
          const transaction = database.transaction(storeName, mode);
          stop = () => transaction.abort();
          const answer = ask(transaction.objectStore(storeName));
          transaction.oncomplete = () => end(() => resolve(answer()));
          transaction.onabort = () => end(() => reject(transaction.error));
        }
      } catch (error) {
        end(() => reject(error));
      }
      // Once what was asked is done, so that no tab stands in the way of another.
      database.close();
    };
  });
}

/** Some browsers offer no storage at all, so there is nothing in it. */
const isOffered = () => globalThis.indexedDB !== undefined && globalThis.indexedDB !== null;

const bytes = (value: unknown) => (value instanceof Uint8Array ? value : null);
const number = (value: unknown) => (typeof value === "number" ? value : 0);

/** What the storage itself has. */
async function look() {
  const found = await use("readonly", (store) => {
    const asked = [keptKey, knownKey, removalsKey].map((key) => store.get(key));
    return () => asked.map(({ result }) => result as unknown);
  });
  const [kept, known, removals] = found;
  seen = bytes(kept) !== null;
  return { kept: bytes(kept), known: bytes(known), stored: number(removals) };
}

/**
 * What is kept and known here, or `null`, and what `write` needs. It is rejected if the storage
 * cannot be read: that is not the same as an empty one.
 */
export async function read(): Promise<{
  kept: Uint8Array | null;
  known: Uint8Array | null;
  since: Since;
}> {
  if (visit !== undefined && visit.kept !== null) {
    const { stored, ...rest } = visit;
    return { ...rest, since: { stored, heard } };
  }
  if (!isOffered()) {
    return { kept: null, known: visit?.known ?? null, since: { stored: null, heard } };
  }
  // Before the storage is asked, as another tab may tell something meanwhile.
  const before = heard;
  try {
    const { stored, kept, known } = await look();
    // What it did not take is the newer one.
    return { kept, known: visit?.known ?? known, since: { stored, heard: before } };
  } catch {
    // Nobody can say what is in it. If it never showed any keys, what this worker removed was
    // its own, and someone can go on for the visit.
    if (visit === undefined || seen) {
      throw new Failed("failed");
    }
    return { kept: null, known: visit.known, since: { stored: null, heard: before } };
  }
}

/**
 * Keeps this in the place of what was there. If the browser refuses, it lasts for the visit. If the
 * keys were removed since the step began, nothing is written, and the answer is `false`.
 */
export async function write({ kept, known }: Remembered, since: Since): Promise<boolean> {
  if (since.heard !== heard) {
    return false;
  }
  if (since.stored !== null) {
    try {
      const written = await use("readwrite", (store) => {
        const asked = store.get(removalsKey);
        let still = false;
        asked.onsuccess = () => {
          still = number(asked.result) === since.stored;
          if (still) {
            store.put(kept, keptKey);
            store.put(known, knownKey);
          }
        };
        return () => still;
      });
      if (written) {
        visit = undefined;
        seen = true;
      }
      return written;
    } catch {
      if (since.heard !== heard) {
        return false;
      }
    }
  }
  visit = { kept, known, stored: since.stored };
  return true;
}

/**
 * Removes the keys, and says what is left of any: `nothing`, `keys`, or `unknown` if the storage
 * says nothing and never showed any. What the device knows of the household stays.
 */
export async function remove(): Promise<"nothing" | "keys" | "unknown"> {
  heard += 1;
  visit &&= { ...visit, kept: null };
  if (!isOffered()) {
    return "nothing";
  }
  const removal = (counted: boolean) =>
    use("readwrite", (store) => {
      if (counted) {
        const asked = store.get(removalsKey);
        asked.onsuccess = () => {
          store.put(number(asked.result) + 1, removalsKey);
        };
      }
      store.delete(keptKey);
      return () => {};
    });
  try {
    // A full storage may have no room for the number. Then the other tabs only hear it.
    await removal(true).catch(() => removal(false));
    seen = false;
    return "nothing";
  } catch {
    // Perhaps there is nothing to remove.
    const left = await look().catch(() => null);
    if (left !== null) {
      return left.kept === null ? "nothing" : "keys";
    }
    visit ??= { kept: null, known: null, stored: null };
    return seen ? "keys" : "unknown";
  }
}

/** Another tab removed the keys: what lasts for the visit here goes too. */
export function signedOutElsewhere(): void {
  heard += 1;
  visit &&= { ...visit, kept: null };
}
