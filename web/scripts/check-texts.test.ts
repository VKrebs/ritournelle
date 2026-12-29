import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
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
  const top = languages(
    { a: "{n, selectordinal, one {#st} other {#th}}" },
    { a: "{n, selectordinal, one {#er} other {#e}}" },
  );
  assert.deepEqual(findProblems(top), [
    'en.json: a lacks the plural form "two" of {n}',
    'en.json: a lacks the plural form "few" of {n}',
  ]);
});

test("refuses a visible text in program code, naming the file and the line", () => {
  for (const name of [
    "aria-label",
    "aria-description",
    "aria-roledescription",
    "aria-valuetext",
    "aria-placeholder",
    "alt",
    "title",
    "placeholder",
    "label",
  ]) {
    assert.deepEqual(code(`export const Close = () => (\n  <input ${name}="Close" />\n);`), [
      `src/parts/Close.tsx:2: hard-coded text in ${name}: "Close"`,
    ]);
  }
});

test("accepts the name of a text given to a component, and only there", () => {
  const top = folder({
    "languages/en.json": { "today.title": "Today" },
    "Today.tsx": `export const Today = () => (
      <Page title="today.title">
        <p title="today.title" />
        <Page title="Today" />
      </Page>
    );`,
  });
  assert.deepEqual(findProblems(top), [
    'src/Today.tsx:3: hard-coded text in title: "today.title"',
    'src/Today.tsx:4: hard-coded text in title: "Today"',
  ]);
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

test("refuses a translation that drops a plural", () => {
  const top = languages({ a: plural }, { a: "{count} tâches" });
  assert.deepEqual(findProblems(top), ["fr.json: a lacks a plural on {count}, which en.json has"]);
});

test("refuses a translation that counts in order where English counts how many", () => {
  const top = languages({ a: plural }, { a: "{count, selectordinal, one {#er} other {#e}}" });
  assert.deepEqual(findProblems(top), ["fr.json: a lacks a plural on {count}, which en.json has"]);
});

test("accepts a plural that English does not have", () => {
  const top = languages({ a: "{count} left" }, { a: "{count, plural, one {#} other {#}}" });
  assert.deepEqual(findProblems(top), []);
});

test("accepts `other` alone in a language without plural forms", () => {
  const top = folder({
    "languages/en.json": { a: plural },
    "languages/ja.json": { a: "{count, plural, other {# 件}}" },
    "languages/pt-BR.json": { a: "{count, plural, one {#} other {#}}" },
  });
  assert.deepEqual(findProblems(top), []);
});

test("refuses a language file that is not named after a language", () => {
  for (const file of ["spanish.json", "es_ES.json"]) {
    const top = folder({ "languages/en.json": { a: "A" }, [`languages/${file}`]: {} });
    assert.deepEqual(findProblems(top), [
      `${file} is not named after a language code, such as es.json or pt-BR.json`,
    ]);
  }
});

test("refuses a language file that does not hold texts by name", () => {
  for (const content of ["null", "[]", '"Bonjour"']) {
    assert.deepEqual(findProblems(languages({ a: "A" }, content)), [
      "fr.json does not hold texts by their names",
    ]);
  }
});

/** Runs the check as `npm run lint` does, on another web folder. */
function command(web: string) {
  const entry = join(import.meta.dirname, "lint-texts.ts");
  return spawnSync(process.execPath, [entry, web], { encoding: "utf8" });
}

test("the command succeeds, silently, for good texts", () => {
  const { status, stderr } = command(languages({ a: "A" }, { a: "A" }));
  assert.equal(stderr, "");
  assert.equal(status, 0);
});

test("the command fails for faulty texts and prints each problem", () => {
  const { status, stderr } = command(languages({ a: "A", b: "B" }, {}));
  assert.equal(stderr, "fr.json lacks a\nfr.json lacks b\n");
  assert.equal(status, 1);
});

test("refuses an ordinary space where French needs one that does not break", () => {
  const texts = {
    opening: "Choisissez « Partager\u00a0»",
    closing: "Choisissez «\u00a0Partager »",
    colon: "Voici : oui",
    semicolon: "Oui ; non",
    exclamation: "Oui !",
    question: "Oui ?",
    inside: "{count, plural, one {# tâche : oui} other {# tâches}}",
  };
  const english = { ...texts, inside: "{count, plural, one {#} other {#}}" };
  assert.deepEqual(
    findProblems(languages(english, texts)),
    Object.keys(texts).map(
      (name) =>
        `fr.json: ${name} has an ordinary space beside « » : ; ! or ?; write \\u00a0 or \\u202f`,
    ),
  );
});

test("accepts French spaces that do not break, and leaves other languages alone", () => {
  const french = "«\u00a0Oui\u00a0»\u00a0: non\u202f; si\u202f! quoi\u202f?";
  const english = "Say « yes » : no ; so ! what ?";
  assert.deepEqual(findProblems(languages({ a: english }, { a: french })), []);
});

test("leaves alone the spaces that are part of a format, not of the words", () => {
  const formats = "{day, date, ::EEEEdMMMM} {n, number, ::compact-short}";
  assert.deepEqual(findProblems(languages({ a: formats }, { a: formats })), []);
});

test("refuses a value whose kind or form is changed", () => {
  const english = "{day, date, ::EEEEdMMMM}, {day, date, short}, {time, time, short}, {n, number}";
  for (const [wanted, written] of [
    ["{n, number}", "{n}"],
    ["{n, number}", "{n, number, ::percent}"],
    ["{day, date, ::EEEEdMMMM}", "{day, date, ::EEEdMMMM}"],
    ["{day, date, short}", "{day, date, long}"],
    ["{time, time, short}", "{time, time}"],
  ] as const) {
    assert.deepEqual(
      findProblems(languages({ a: english }, { a: english.replace(wanted, written) })),
      [`fr.json: a lacks ${wanted}`, `fr.json: a has ${written}, which en.json does not have`],
    );
  }
});

test("refuses a date that asks for a moment, and a time that asks for a day", () => {
  // A day has no time and no zone, and a moment is not given to a date.
  for (const [text, problem] of [
    ["{day, date, ::jmm}", "{day} is a date, which has no time or time zone"],
    ["{day, date, ::dMMMjmm}", "{day} is a date, which has no time or time zone"],
    ["{day, date, ::yMdz}", "{day} is a date, which has no time or time zone"],
    ["{at, time, ::dMMMM}", "{at} is a time, which has no date"],
    ["{at, time, ::EEEEjmm}", "{at} is a time, which has no date"],
    ["{at, time, ::mmss}", "{at} is a time, which needs an hour"],
    ["{at, time, ::z}", "{at} is a time, which needs an hour"],
    [
      "{n, plural, one {{at, date, short}} other {{at, time, short}}}",
      "{at} cannot be both a date and a time",
    ],
  ] as const) {
    assert.deepEqual(beside(text, text), [`en.json: a: ${problem}`, `fr.json: a: ${problem}`]);
  }
  const fine =
    "{day, date, full} {day, date, ::GyMMMMEEEEd} {at, time, long} {to, time, ::Hmsz} {on, time, ::h} {by, time}";
  assert.deepEqual(beside(fine, fine), []);
});

test("compares the values inside plural forms too", () => {
  const form = (value: string) => `{n, plural, one {# ${value}} other {# ${value}}}`;
  assert.deepEqual(
    findProblems(languages({ a: form("{day, date, short}") }, { a: form("{day, date}") })),
    [
      "fr.json: a lacks {day, date, short}",
      "fr.json: a has {day, date}, which en.json does not have",
    ],
  );
});

test("accepts the values in another order, and an hour written as each language does", () => {
  const top = languages(
    { a: "{day, date, ::EEEEdMMMM} at {at, time, ::jmm}: {n, number}" },
    { a: "{n, number} à {at,time,::jmm}, {day,date,::EEEEdMMMM}" },
  );
  assert.deepEqual(findProblems(top), []);
});

/** The problems of a French, or other, text beside an English one. */
function beside(english: string, other: string, language = "fr"): string[] {
  const top = folder({
    "languages/en.json": { a: english },
    [`languages/${language}.json`]: { a: other },
  });
  return findProblems(top);
}

const lost = (form: string, language = "fr") =>
  `${language}.json: a lacks # in the form "${form}" of {count}, so the number is not shown`;

test("refuses a plural form that lost its number", () => {
  // French counts none as one, so its "one" is not one number alone.
  assert.deepEqual(beside(plural, "{count, plural, one {tâche} other {tâches}}"), [
    lost("one"),
    lost("other"),
  ]);
  // Written between apostrophes, it is a plain sign.
  assert.deepEqual(beside(plural, "{count, plural, one {# tâche} other {'#' tâches}}"), [
    lost("other"),
  ]);
  // Slovenian says "two" for 102 as well, and Polish "other" for 1.5 alone.
  assert.deepEqual(
    beside(plural, "{count, plural, one {# a} two {b} few {# c} other {# d}}", "sl"),
    [lost("two", "sl")],
  );
  assert.deepEqual(
    beside(plural, "{count, plural, one {a} few {# b} many {# c} other {d}}", "pl"),
    [lost("other", "pl")],
  );
  // French says "many" for a million.
  assert.deepEqual(beside(plural, "{count, plural, one {# a} many {b} other {# c}}"), [
    lost("many"),
  ]);
  // English shows the number by itself.
  assert.deepEqual(beside("{count} left", "{count, plural, one {# reste} other {restent}}"), [
    lost("other"),
  ]);
});

test("accepts a form without its number where it stands for one number alone", () => {
  assert.deepEqual(beside(plural, "{count, plural, =1 {una} other {#}}", "es"), []);
  assert.deepEqual(beside(plural, "{count, plural, one {una} other {#}}", "es"), []);
  // With a form for none, the French "one" is for one alone.
  assert.deepEqual(beside(plural, "{count, plural, =0 {rien} one {une} other {#}}"), []);
  assert.deepEqual(
    beside(
      plural,
      "{count, plural, zero {a} one {b} two {c} few {# d} many {# e} other {# f}}",
      "cy",
    ).filter((problem) => /zero|one|two/.test(problem)),
    [],
  );
});

test("asks for the number only where English shows it", () => {
  assert.deepEqual(
    beside(
      "{count, plural, one {It is} other {They are}}",
      "{count, plural, one {Elle est} other {Elles sont}}",
    ),
    [],
  );
  assert.deepEqual(
    beside(
      "{count, plural, one {# chore} other {# chores}}: {count, plural, one {it} other {them}}",
      "{count, plural, one {# tâche} other {# tâches}}\u00a0: {count, plural, one {la} other {les}}",
    ),
    [],
  );
  // A plain "a chore" for one, where the French form is for none too.
  assert.deepEqual(
    beside(
      "{count, plural, one {A chore} other {# chores}}",
      "{count, plural, one {Une tâche} other {# tâches}}",
    ),
    [lost("one")],
  );
});

test("refuses a language written from right to left, and says so", () => {
  for (const [code, name] of [
    ["he", "Hebrew"],
    ["ar", "Arabic"],
    ["az-Arab", "Azerbaijani (Arabic)"],
  ]) {
    const top = folder({ "languages/en.json": { a: "A" }, [`languages/${code}.json`]: {} });
    assert.deepEqual(findProblems(top), [
      `${code}.json: ${name} is written from right to left, which the app cannot show yet`,
    ]);
  }
});

test("refuses a language file whose name is not in its usual form", () => {
  for (const [file, usual] of [
    ["pt-br.json", "pt-BR.json"],
    ["FR.json", "fr.json"],
  ]) {
    const top = folder({ "languages/en.json": { a: "A" }, [`languages/${file}`]: { a: "A" } });
    assert.deepEqual(findProblems(top), [`${file} must be named ${usual}`]);
  }
});

test("refuses dates and numbers that are formatted outside formats.ts", () => {
  const source = `export function show(day: Date, count: number) {
    new Intl.DateTimeFormat("en").format(day);
    Intl.NumberFormat("en").format(count);
    new Intl.RelativeTimeFormat("en");
    new Intl.ListFormat("en");
    day.toLocaleString();
    day.toLocaleDateString("en");
    day?.toLocaleTimeString();
  }`;
  const top = folder({ "languages/en.json": {}, "shell/day.ts": source });
  assert.deepEqual(
    findProblems(top),
    [
      "2: Intl.DateTimeFormat",
      "3: Intl.NumberFormat",
      "4: Intl.RelativeTimeFormat",
      "5: Intl.ListFormat",
      "6: toLocaleString",
      "7: toLocaleDateString",
      "8: toLocaleTimeString",
    ].map((found) => {
      const [line, use] = found.split(": ");
      return `src/shell/day.ts:${line}: ${use} belongs in formats.ts`;
    }),
  );
});

test("accepts them in formats.ts and in tests, and the other uses of Intl anywhere", () => {
  const formats = 'new Intl.DateTimeFormat("en"); (1).toLocaleString();';
  const other = `const rules = new Intl.PluralRules("en") as unknown as Intl.NumberFormat;
    const names = new Intl.DisplayNames(["en"], { type: "region" });
    const sorted = new Intl.Collator("en");
    export const capital = "a".toLocaleUpperCase("tr") + "A".toLocaleLowerCase("tr");
    export type Options = Intl.DateTimeFormatOptions;`;
  const top = folder({
    "languages/en.json": {},
    "formats.ts": formats,
    "formats.test.ts": formats,
    "names.ts": other,
  });
  assert.deepEqual(findProblems(top), []);
});
