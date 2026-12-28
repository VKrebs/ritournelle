// What is kept on this device. Nothing of it is needed to run the app, and the browser may refuse
// any use of its storage, so nothing here throws.

const prefix = "ritournelle.";

/** What the storage refused to take, which then lasts until the page closes. */
const refused = new Map<string, string | null>();

/** Keeps a value under a name, or removes it with `null`. */
export function keep(name: string, value: string | null): void {
  try {
    if (value === null) {
      window.localStorage.removeItem(prefix + name);
    } else {
      window.localStorage.setItem(prefix + name, value);
    }
    refused.delete(name);
  } catch {
    refused.set(name, value);
  }
}

/** The value kept under a name, or `null`. */
export function kept(name: string): string | null {
  const value = refused.get(name);
  if (value !== undefined) {
    return value;
  }
  try {
    return window.localStorage.getItem(prefix + name);
  } catch {
    return null;
  }
}
