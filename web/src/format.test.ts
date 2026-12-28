import assert from "node:assert/strict";
import { test } from "node:test";
import { formatText } from "./format.ts";
import { formatsFor } from "./formats.ts";

// No screen shows a count yet, so the test brings messages of its own.
function counts(language: string, message: string): string {
  const formats = formatsFor(language, "FR");
  return [0, 1, 2].map((count) => formatText(message, formats, { count })).join(" ");
}

const chores = "{count, plural, one {# chore} other {# chores}}";

test("counts follow the rules of English", () => {
  assert.equal(counts("en", chores), "0 chores 1 chore 2 chores");
});

test("counts follow the rules of French, where zero is singular", () => {
  const message = "{count, plural, one {# tâche} other {# tâches}}";
  assert.equal(counts("fr", message), "0 tâche 1 tâche 2 tâches");
});

test("a text holds no markup", () => {
  const formats = formatsFor("en", "US");
  assert.equal(formatText("a <b> {name}", formats, { name: "c" }), "a <b> c");
});

test("counts and dates in a text follow the country", () => {
  const france = formatsFor("en", "FR");
  const states = formatsFor("en", "US");
  assert.equal(formatText(chores, france, { count: 1200 }), "1\u00a0200 chores");
  assert.equal(formatText(chores, states, { count: 1200 }), "1,200 chores");
  assert.equal(formatText("{n, number}", france, { n: 1000.5 }), "1\u00a0000,5");
  assert.equal(formatText("{n, number, ::percent}", states, { n: 0.5 }), "50%");

  const day = { year: 2026, month: 12, day: 28 };
  const time = new Date(2026, 11, 28, 14, 30);
  const written = "{day, date, ::EEEEdMMMM}";
  assert.equal(formatText(written, france, { day }), "Monday 28 December");
  assert.equal(formatText(written, states, { day }), "Monday, December 28");
  assert.equal(formatText("{day, date, short}", france, { day }), "28/12/2026");
  assert.equal(formatText("{day, date}", states, { day }), "12/28/2026");
  assert.equal(formatText("{time, time}", france, { time }), "14:30");
  assert.equal(formatText("{time, time, short}", states, { time }), "2:30\u00a0PM");
});

// The typeface file that every device has lacks this space, so the browser would ask the server
// for another one.
test("a narrow space in a text is written as an ordinary one that does not break", () => {
  const france = formatsFor("fr", "FR");
  assert.equal(
    formatText("Quoi\u202f? {name}\u202f!", france, { name: "Ça\u202f;" }),
    "Quoi\u00a0? Ça\u00a0;\u00a0!",
  );
});
