// What the device keeps for its member, in the browser's storage: one list of bytes, as `Kept` in
// `crates/core/src/device.rs` writes it. Whoever reads it can do all that the member can.

const databaseName = "ritournelle";
const storeName = "kept";
const key = "member";

/**
 * What the storage did not take, for as long as this worker runs: the bytes, or `null` for what it
 * did not delete. If it is `undefined`, the storage has the last word.
 */
let refused: Uint8Array | null | undefined;

/** Does one thing, and closes the database again, so that no tab stands in the way of another. */
function use<T>(
  mode: IDBTransactionMode,
  ask: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open(databaseName, 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore(storeName);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const database = opening.result;
      try {
        const transaction = database.transaction(storeName, mode);
        const asked = ask(transaction.objectStore(storeName));
        transaction.oncomplete = () => resolve(asked.result);
        transaction.onabort = () => reject(transaction.error);
      } catch (error) {
        reject(error);
      }
      // Once what was asked is done.
      database.close();
    };
  });
}

/** What is kept, or `null`. A storage that cannot be read holds nothing. */
export async function read(): Promise<Uint8Array | null> {
  if (refused !== undefined) {
    return refused;
  }
  const kept = await use<unknown>("readonly", (store) => store.get(key)).catch(() => null);
  return kept instanceof Uint8Array ? kept : null;
}

/** Keeps this in the place of what was there. If the browser refuses, it lasts for the visit. */
export async function write(bytes: Uint8Array): Promise<void> {
  try {
    await use("readwrite", (store) => store.put(bytes, key));
    refused = undefined;
  } catch {
    refused = bytes;
  }
}

/**
 * Keeps nothing any more. Says whether nothing is left: what the browser never took, it does not
 * have to delete.
 */
export async function remove(): Promise<boolean> {
  try {
    await use("readwrite", (store) => store.delete(key));
    refused = undefined;
    return true;
  } catch {
    const neverTaken = refused instanceof Uint8Array;
    refused = null;
    return neverTaken;
  }
}

/** Forgets what was refused here, as another tab signed out since. */
export function trustStorage(): void {
  refused = undefined;
}
