import assert from "node:assert/strict";
import { test } from "node:test";
import { preferredLanguage } from "./preferred.ts";

test("the first language of the browser that the app has", () => {
  const languages = ["en", "fr", "pt", "pt-BR"];
  assert.equal(preferredLanguage(["fr"], languages), "fr");
  assert.equal(preferredLanguage(["ja", "fr-CA", "en"], languages), "fr");
  assert.equal(preferredLanguage(["pt-BR"], languages), "pt-BR");
  assert.equal(preferredLanguage(["pt-PT"], languages), "pt");
  // Not a language tag, as some browsers on Linux give.
  assert.equal(preferredLanguage(["C", "en-US@posix"], languages), "en");
  assert.equal(preferredLanguage(["ja"], languages), "en");
  assert.equal(preferredLanguage([], languages), "en");
});

test("another variant of a language is better than the next language", () => {
  const languages = ["en", "fr", "pt-BR"];
  assert.equal(preferredLanguage(["pt-PT", "fr"], languages), "pt-BR");
  assert.equal(preferredLanguage(["pt", "en"], languages), "pt-BR");
  // A language whose code only starts the same is another one.
  assert.equal(preferredLanguage(["p", "ptx"], languages), "en");
});

test("the two codes of Norwegian are one language", () => {
  for (const wanted of ["nb", "nb-NO", "no", "no-NO"]) {
    assert.equal(preferredLanguage([wanted], ["en", "nb"]), "nb", wanted);
    assert.equal(preferredLanguage([wanted], ["en", "no"]), "no", wanted);
  }
});
