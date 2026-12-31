// Which passwords are too easy to guess. Someone who has the server's data can try as many as they
// like, and a password is what opens the household. So its length counts, and that it is not
// something that is tried first. Digits and signs are not asked for: they make passwords worse.
//
// It runs in the page while someone types. Node runs it as it is, for its tests.
import { settledPassword, settledUserName } from "./keeper/form.ts";
import type { TextName } from "./language";

const least = 16;
/** What has to be left of a password without what is easily guessed. */
const enough = 10;

/** Neighbours on keyboards, as people run along them: rows, and the columns from the top. */
const rows = [
  "1234567890",
  "abcdefghijklmnopqrstuvwxyz",
  // English, French and German keyboards.
  "qwertyuiop",
  "asdfghjkl",
  "zxcvbnm",
  "azertyuiop",
  "qsdfghjklm",
  "wxcvbn",
  "qwertzuiop",
  "yxcvbnm",
  "1qaz",
  "2wsx",
  "3edc",
  "4rfv",
  "5tgb",
  "6yhn",
  "7ujm",
].flatMap((row) => [row, [...row].reverse().join("")]);
/** Shorter runs are in many words, such as "ert" in "liberty". */
const shortestRun = 4;

let common: ReadonlySet<string> = new Set();

/** Takes `common-passwords.txt`, whose first lines are a notice. Until then none is known. */
export function knowCommon(list: string): void {
  common = new Set(list.slice(list.indexOf("\n\n") + 2).split("\n"));
}

/** The length of the piece that the password says again and again, or else its own. */
function pieceOf(signs: string[]): number {
  for (let length = 1; length <= signs.length / 2; length += 1) {
    if (signs.every((sign, at) => at < length || sign === signs[at - length])) {
      return length;
    }
  }
  return signs.length;
}

/** Whether these are neighbours, one after the other, or one key again and again. */
const isRun = (signs: string) =>
  rows.some((row) => row.includes(signs)) || signs === signs.charAt(0).repeat(signs.length);

/** How long it is if each run counts as one sign. */
function withoutRuns(password: string): number {
  let count = 0;
  for (let at = 0; at < password.length; count += 1) {
    let end = at + shortestRun;
    if (end > password.length || !isRun(password.slice(at, end))) {
      at += 1;
      continue;
    }
    while (end < password.length && isRun(password.slice(at, end + 1))) {
      end += 1;
    }
    at = end;
  }
  return count;
}

/** Whether these open the same, however a keyboard writes the accents. */
export const isSame = (one: string, other: string) =>
  settledPassword(one) === settledPassword(other);

/** What is wrong with this password for this user, or `null`. */
export function passwordProblem(password: string, userName: string): TextName | null {
  const settled = settledPassword(password);
  if ([...settled].length < least) {
    return "password.short";
  }
  const small = settled.toLowerCase();
  if (common.has(small)) {
    return "password.common";
  }
  if (pieceOf([...small]) < least) {
    return "password.repeated";
  }
  const name = settledUserName(userName.trim());
  if ([...name].length > 2 && [...small.replaceAll(name, "")].length < enough) {
    return "password.userName";
  }
  return withoutRuns(small) < enough ? "password.keys" : null;
}
