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

const digits = "1234567890";
const alphabet = "abcdefghijklmnopqrstuvwxyz";

/** One of each in turns, as in "1q2w3e4r". */
const inTurns = (one: string, other: string) =>
  [...one].map((sign, at) => sign + (other[at] ?? "")).join("");

/** Neighbours on keyboards, as people run along them: rows, and the columns from the top. */
const rows = [
  digits,
  alphabet,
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
  // The top row in French, and with Shift in English and German.
  "&é\"'(-è_çà)=",
  "!@#$%^&*()_+",
  '!"§$%&/()=',
  // Russian.
  "йцукенгшщзхъ",
  "фывапролджэ",
  "ячсмитьбю",
  "абвгдежзийклмнопрстуфхцчшщъыьэюя",
  ...["qwertyuiop", "azertyuiop", "qwertzuiop", alphabet].flatMap((letters) => [
    inTurns(digits, letters),
    inTurns(letters.slice(0, digits.length), digits),
  ]),
].flatMap((row) => [row, [...row].reverse().join("")]);
/** Shorter runs are in many words, such as "ert" in "liberty". */
const shortestRun = 4;

let common: ReadonlySet<string> = new Set();

/** Takes `common-passwords.txt`, whose first lines are a notice. Until then none is known. */
export function knowCommon(list: string): void {
  common = new Set(list.slice(list.indexOf("\n\n") + 2).split("\n"));
}

/** What people count as one sign each, such as a flag or a letter with its accents. */
function signsOf(text: string): string[] {
  // Firefox has it since 125, and the page is built for 114 on. Without it a few signs, most of
  // them emoji, count as several.
  if (!("Segmenter" in Intl)) {
    return [...text];
  }
  return Array.from(new Intl.Segmenter().segment(text), ({ segment }) => segment);
}

/**
 * Whether nothing but these stands around a common password or a repeated piece: digits, signs and
 * at most one letter. People add that to a password that was refused. A word may be a good one.
 */
const isLittle = (around: string[]) =>
  around.length < enough && around.filter((sign) => /\p{L}/u.test(sign)).length <= 1;

/** The password, and what is left of it without a little at either end, if that is long enough. */
function* cores(signs: string[]): Generator<string[]> {
  for (let start = 0; start < enough; start += 1) {
    for (let end = signs.length; end - start >= least; end -= 1) {
      if (!isLittle([...signs.slice(0, start), ...signs.slice(end)])) {
        break;
      }
      yield signs.slice(start, end);
    }
  }
}

/** Where a piece of this length that begins here is no longer said again. */
function endOfRepeats(signs: string[], at: number, length: number): number {
  let end = at + length;
  while (end < signs.length && signs[end] === signs[end - length]) {
    end += 1;
  }
  // The sign between two, as in "lilas lilas", need not follow the last one.
  return end - at >= 2 * length - 1 ? end : at + length;
}

/** Whether it only says a piece again and again that is too short by itself. */
function isRepeated(signs: string[]): boolean {
  for (let length = 1; length < least; length += 1) {
    if (endOfRepeats(signs, 0, length) === signs.length) {
      return true;
    }
  }
  return false;
}

/** Whether these are neighbours, one after the other, or one key again and again. */
const isRun = (signs: string[]) =>
  signs.every((sign) => sign === signs[0]) || rows.some((row) => row.includes(signs.join("")));

/** Where the run that begins here ends, or `at` if none does. */
function endOfRun(signs: string[], at: number): number {
  let end = at + shortestRun;
  if (end > signs.length || !isRun(signs.slice(at, end))) {
    return at;
  }
  while (end < signs.length && isRun(signs.slice(at, end + 1))) {
    end += 1;
  }
  return end;
}

/** How many signs are left if each run counts as one. */
function withoutRuns(signs: string[]): number {
  let count = 0;
  for (let at = 0; at < signs.length; count += 1) {
    at = Math.max(at + 1, endOfRun(signs, at));
  }
  return count;
}

/** Whether these open the same, however a keyboard writes the accents. */
export const isSame = (one: string, other: string) =>
  settledPassword(one) === settledPassword(other);

/** The signs without what is said again right after a piece, which counts once. */
function withoutRepeats(signs: string[]): string[] {
  const left: string[] = [];
  for (let at = 0; at < signs.length; ) {
    // Shorter ones are in many words, as in "coucou". Longer ones are enough by themselves.
    let [length, end] = [1, at + 1];
    for (let longer = shortestRun; longer < enough && length === 1; longer += 1) {
      const found = endOfRepeats(signs, at, longer);
      if (found - at - longer >= shortestRun) {
        [length, end] = [longer, found];
      }
    }
    left.push(...signs.slice(at, at + length));
    at = end;
  }
  return left;
}

/** What is wrong with this password for this user, or `null`. */
export function passwordProblem(password: string, userName: string): TextName | null {
  const settled = settledPassword(password);
  if (signsOf(settled).length < least) {
    return "password.short";
  }
  const small = settled.toLowerCase();
  const signs = signsOf(small);
  const name = settledUserName(userName.trim());
  if (signsOf(name).length > 2 && signsOf(small.replaceAll(name, "")).length < enough) {
    return "password.userName";
  }
  if (withoutRuns(signs) < enough) {
    return "password.keys";
  }
  const inside = [...cores(signs)];
  if (inside.some((core) => common.has(core.join("")))) {
    return "password.common";
  }
  const isRepeating = inside.some(isRepeated) || withoutRuns(withoutRepeats(signs)) < enough;
  return isRepeating ? "password.repeated" : null;
}
