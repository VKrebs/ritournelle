import assert from "node:assert/strict";
import { test } from "node:test";
import { formatText } from "./format.ts";

// No screen shows a count yet, so the test brings messages of its own.
function counts(language: string, message: string): string {
  return [0, 1, 2].map((count) => formatText(message, language, { count })).join(" ");
}

test("counts follow the rules of English", () => {
  const message = "{count, plural, one {# chore} other {# chores}}";
  assert.equal(counts("en", message), "0 chores 1 chore 2 chores");
});

test("counts follow the rules of French, where zero is singular", () => {
  const message = "{count, plural, one {# tâche} other {# tâches}}";
  assert.equal(counts("fr", message), "0 tâche 1 tâche 2 tâches");
});

test("a text holds no markup", () => {
  assert.equal(formatText("a <b> {name}", "en", { name: "c" }), "a <b> c");
});
