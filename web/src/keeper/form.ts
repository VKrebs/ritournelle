// The one form of what someone types to sign in. Another spelling of the same name or password
// would open nothing.

/** What nobody sees: both joiners, and the characters that pick a shape. */
const unseen = /[\p{Join_Control}\p{Variation_Selector}]/gu;

/**
 * A user name in its settled form, in the steps that `UserName` in `crates/core/src/unlock.rs`
 * lists. The dots above go only once the joiners are gone, which could stand between.
 */
export function settledUserName(typed: string): string {
  return typed
    .normalize("NFKC")
    .toLowerCase()
    .replaceAll("ı", "i")
    .replace(unseen, "")
    .replace(/i\u0307+/g, "i")
    .normalize("NFKC");
}

/** Keyboards write accents in two ways. Nothing else is changed, not even a space at the end. */
export function settledPassword(typed: string): string {
  return typed.normalize("NFC");
}
