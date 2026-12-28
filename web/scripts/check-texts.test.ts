import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { findProblems } from "./check-texts.ts";

/** A web folder with these files under `src`. A language is given as its texts. */
function folder(files: Record<string, string | object>): string {
  const top = mkdtempSync(join(tmpdir(), "ritournelle-check-"));
  mkdirSync(join(top, "src", "languages"), { recursive: true });
  for (const [name, content] of Object.entries(files)) {
    const file = join(top, "src", name);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, typeof content === "string" ? content : JSON.stringify(content));
  }
  return top;
}

function languages(en: object | string, fr: object | string): string {
  return folder({ "languages/en.json": en, "languages/fr.json": fr });
}

function code(source: string): string[] {
  return findProblems(folder({ "languages/en.json": {}, "parts/Close.tsx": source }));
}

const plural = "{count, plural, one {# chore} other {# chores}}";

test("accepts complete languages and code without texts", () => {
  const top = folder({
    "languages/en.json": { "chores.count": plural, "today.empty": "Nothing for {name}" },
    "languages/fr.json": { "chores.count": plural, "today.empty": "Rien pour {name}" },
    "App.tsx": `export const App = ({ t }) => (
      <img alt="" src="/a.png" role="status" title={t("today.empty")} aria-label={t("a", { b: "c" })} />
    );`,
  });
  assert.deepEqual(findProblems(top), []);
});

test("names a text that a language lacks", () => {
  const top = languages({ "today.empty": "Nothing" }, {});
  assert.deepEqual(findProblems(top), ["fr.json lacks today.empty"]);
});

test("names a text that English does not have", () => {
  const top = languages({}, { "today.empty": "Rien" });
  assert.deepEqual(findProblems(top), ["fr.json has today.empty, which en.json does not have"]);
});

test("refuses a text that is empty or cannot be read", () => {
  const top = languages(
    { a: "A", b: "B", c: "C" },
    { a: " ", b: "{count, plural, one {#}}", c: 1 },
  );
  assert.deepEqual(findProblems(top), [
    "fr.json: a is empty",
    "fr.json: b cannot be read: MISSING_OTHER_CLAUSE",
    "fr.json: c is not a text",
  ]);
});

test("refuses a language file that cannot be read", () => {
  const [problem, ...others] = findProblems(languages({}, "{"));
  assert.match(problem ?? "", /^fr\.json cannot be read: /);
  assert.deepEqual(others, []);
});

test("refuses different values", () => {
  const top = languages({ a: "{count} left" }, { a: "reste {number}" });
  assert.deepEqual(findProblems(top), ["fr.json: a takes {number}, but en.json takes {count}"]);
});

test("sees the values inside a plural form", () => {
  const top = languages(
    { a: "{count, plural, one {{name}} other {{name}}}" },
    { a: "{count, plural, one {x} other {x}}" },
  );
  assert.deepEqual(findProblems(top), [
    "fr.json: a takes {count}, but en.json takes {count}, {name}",
  ]);
});

test("refuses a missing plural form", () => {
  // French uses "one" for 0 and 1, so naming 1 alone leaves 0 without its form.
  const top = languages(
    { a: "{count, plural, =1 {# chore} other {# chores}}" },
    { a: "{count, plural, =1 {# tâche} other {# tâches}}" },
  );
  assert.deepEqual(findProblems(top), ['fr.json: a lacks the plural form "one" of {count}']);
});

test("checks the forms of ordinal numbers", () => {
  const top = languages({ a: "{n, selectordinal, one {#st} other {#th}}" }, { a: "{n}" });
  assert.deepEqual(findProblems(top), [
    'en.json: a lacks the plural form "two" of {n}',
    'en.json: a lacks the plural form "few" of {n}',
  ]);
});

test("refuses a visible text in program code, naming the file and the line", () => {
  for (const name of ["aria-label", "aria-description", "alt", "title", "placeholder"]) {
    assert.deepEqual(code(`export const Close = () => (\n  <input ${name}="Close" />\n);`), [
      `src/parts/Close.tsx:2: hard-coded text in ${name}: "Close"`,
    ]);
  }
});

test("finds a text inside an expression", () => {
  const source = `export const Close = ({ open, name, t }) => (
    <p
      title={open ? "Close" : t("open")}
      alt={name && \`Photo of \${name}\`}
      placeholder={name ?? "Name"}
      aria-label={("Shut" as string) + name}
    >
      {\`Hello \${name}\`}
    </p>
  );`;
  assert.deepEqual(code(source), [
    'src/parts/Close.tsx:3: hard-coded text in title: "Close"',
    'src/parts/Close.tsx:4: hard-coded text in alt: "Photo of"',
    'src/parts/Close.tsx:5: hard-coded text in placeholder: "Name"',
    'src/parts/Close.tsx:6: hard-coded text in aria-label: "Shut"',
    'src/parts/Close.tsx:8: hard-coded text between tags: "Hello"',
  ]);
});

test("refuses program code that cannot be read", () => {
  const [problem] = code("export const = ;");
  assert.match(problem ?? "", /^src\/parts\/Close\.tsx cannot be read: /);
});
