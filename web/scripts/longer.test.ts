import assert from "node:assert/strict";
import { test } from "node:test";
import { type MessageFormatElement, parse, TYPE } from "@formatjs/icu-messageformat-parser";
import { longer } from "../e2e/longer.ts";
import { readMessage } from "../src/format.ts";
import english from "../src/languages/en.json" with { type: "json" };

/** The literal words of each form of a message: of the text around, and of each plural form. */
function forms(elements: MessageFormatElement[]): string[] {
  const own = elements.map((part) => (part.type === TYPE.literal ? part.value : "")).join("");
  const inner = elements.flatMap((part) =>
    part.type === TYPE.plural || part.type === TYPE.select
      ? Object.values(part.options).flatMap((option) => forms(option.value))
      : [],
  );
  return [own, ...inner];
}

/** A message without its words: values, plural forms, `#` and forms of dates. */
function shape(elements: MessageFormatElement[]): unknown[] {
  return elements
    .filter((part) => part.type !== TYPE.literal)
    .map((part) =>
      part.type === TYPE.plural || part.type === TYPE.select
        ? {
            ...part,
            // The printer may write the forms in another order, which changes nothing.
            options: Object.entries(part.options)
              .map(([name, option]) => [name, shape(option.value)])
              .sort(),
          }
        : part,
    );
}

/** Sorts texts by their words as written before they were lengthened. */
const byWords = (a: string, b: string) => unrepeated(a).localeCompare(unrepeated(b));
const unrepeated = (text: string) => text.toLowerCase().replace(/(\p{L})\1+/gu, "$1");

const read = (message: string) => parse(message, { ignoreTag: true });
const words = (text: string) => text.match(/\p{L}+/gu) ?? [];

test("every text is at least 40% longer and still a valid message", () => {
  const made = longer(english);
  assert.deepEqual(Object.keys(made), Object.keys(english));
  for (const [name, message] of Object.entries(english)) {
    const found = made[name] ?? "";
    assert.match(found, /^⟦[^⟦⟧]*⟧$/u, name);
    readMessage(found, "en");
    const inside = read(found.slice(1, -1));
    assert.deepEqual(shape(inside), shape(read(message)), name);
    // The forms of a plural in any order.
    const after = forms(inside).sort(byWords);
    for (const [index, before] of forms(read(message)).sort(byWords).entries()) {
      const grown = after[index] ?? "";
      // What has no letter, such as "…", has nothing to grow.
      if (words(before).length === 0) {
        assert.equal(grown, before, name);
        continue;
      }
      assert.ok(grown.length >= before.length * 1.4, `${name}: "${grown}" from "${before}"`);
      // Every word grows, by letters said again and by nothing else.
      const [old, now] = [words(before), words(grown)];
      assert.equal(now.length, old.length, name);
      for (const [at, word] of old.entries()) {
        const repeated = new RegExp(`^${[...word].map((letter) => `${letter}+`).join("")}$`, "iu");
        assert.match(now[at] ?? "", repeated, name);
        assert.ok((now[at] ?? "").length >= word.length * 1.4, `${name}: ${now[at]} from ${word}`);
      }
    }
  }
});

test("a longer plural still picks its forms", () => {
  const { count = "" } = longer({ count: "{count, plural, =0 {None} one {# day} other {# days}}" });
  assert.deepEqual(
    [0, 1, 2].map((value) => readMessage(count, "en").format({ count: value })),
    ["⟦Noonee⟧", "⟦1 ddaay⟧", "⟦2 ddaays⟧"],
  );
});

test("values, plural forms and formats stay as they are", () => {
  assert.deepEqual(
    longer({
      word: "Today",
      capital: "About",
      value: "Version {version}",
      date: "{day, date, ::EEEEdMMMM}",
      count: "{count, plural, =0 {None} one {# day} other {# days}}",
      acronym: "HTTPS",
    }),
    {
      word: "⟦Toodaay⟧",
      capital: "⟦Aaboout⟧",
      value: "⟦Vveersiioon {version}⟧",
      date: "⟦{day, date, ::EEEEdMMMM}⟧",
      count: "⟦{count,plural,one{# ddaay} other{# ddaays} =0{Noonee}}⟧",
      acronym: "⟦HHTTTPS⟧",
    },
  );
});
