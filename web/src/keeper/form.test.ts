import assert from "node:assert/strict";
import { test } from "node:test";
import { settledPassword, settledUserName } from "./form.ts";

test("a user name has one form, however it is typed", () => {
  for (const [typed, settled] of [
    ["lea", "lea"],
    ["Léa", "léa"],
    ["LE\u0301A", "léa"],
    // A Turkish keyboard, and small letters made of its capital: an i with a dot of its own.
    ["İLKER", "ilker"],
    ["ılker", "ilker"],
    ["i\u0307lker", "ilker"],
    ["i\u0307\u0307lker", "ilker"],
    // The joiner goes first, which hides that the dot follows the i.
    ["i\u200d\u0307lker", "ilker"],
    // Letters as wide as Chinese ones, a ligature, a raised digit.
    ["Ｓａｍ", "sam"],
    ["ﬁona²", "fiona2"],
    // What nobody sees.
    ["s\u200ca\u200dm\ufe0f\u{e0100}\u180b\u180f", "sam"],
    // What picks a shape stands between a letter and its accent.
    ["le\ufe0f\u0301a", "léa"],
    ["ΟΔΥΣΣΕΥΣ", "οδυσσευς"],
    // An accent that is no dot stays, and so does a dot that is not on an i.
    ["ì.Ż-_", "ì.ż-_"],
    // Nobody can have these: the shared rules refuse them.
    ["s am ", "s am "],
    ["", ""],
  ] as const) {
    assert.equal(settledUserName(typed), settled, JSON.stringify(typed));
    assert.equal(settledUserName(settled), settled, JSON.stringify(settled));
  }
});

test("a password keeps everything but the way in which accents are written", () => {
  const composed = " Crème brûlée ﬁ² ";
  assert.equal(settledPassword(composed.normalize("NFD")), composed);
  assert.equal(settledPassword(composed), composed);
});
