// What someone types of the recovery code, to show that they wrote it down.

/** What may stand between the characters, and the letters that a code never holds, as digits. */
const settled = (typed: string) =>
  typed
    .replace(/[\s\-\u2010\u2011\u2013\u2014\u2212]/g, "")
    .toUpperCase()
    .replaceAll("O", "0")
    .replace(/[IL]/g, "1");

/** Whether these are its last 4 characters, typed as `read` in `crates/core/src/code.rs` takes them. */
export const endsWith = (code: string, typed: string) => settled(typed) === code.slice(-4);
