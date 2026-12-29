// Run by `lint-texts.ts`. Refuses languages that are incomplete or broken, texts written in the
// program code, and dates and numbers formatted there, outside `formats.ts`. Biome's `noJsxLiterals` refuses plain words between tags; attributes, and
// strings in `{…}` between tags, are refused here. Its `noStrings` option cannot do the latter: it
// also refuses the name in `text("today.empty")`.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { type MessageFormatElement, parse, TYPE } from "@formatjs/icu-messageformat-parser";
import { printAST } from "@formatjs/icu-messageformat-parser/printer.js";
import { type ESTree, parseSync, Visitor } from "vite";
import { readMessage } from "../src/format.ts";

/** The attributes whose value people see, or hear from a screen reader. */
const spoken = [
  "aria-label",
  "aria-description",
  "aria-roledescription",
  "aria-valuetext",
  "aria-placeholder",
  "alt",
  "title",
  "placeholder",
  "label",
];

/** What of `Intl` writes dates and numbers for people, which only `formats.ts` may use. */
const formatters = ["DateTimeFormat", "NumberFormat", "RelativeTimeFormat", "ListFormat"];
/** The methods that do the same: not `toLocaleUpperCase`, which changes letters. */
const formatting = /^toLocale(Date|Time)?String$/;

/** The counts whose plural form every language file must have. */
const counts = Array.from({ length: 1001 }, (_, count) => count);

// The letters of a skeleton, such as `::EEEEdMMMM`. The code gives a date a day, which has no time,
// and a time a moment, which is not written as a date.
const timeFields = /[abBhHkKjJmsSAzZOvVXx]/;
const dateFields = /[GyYuUrQqMLwWdDFgEec]/;
// Without one of these, the app takes the form of a time for that of a date.
const hourFields = /[hHkKjJ]/;

type Plural = {
  value: string;
  type: Intl.PluralRuleType;
  offset: number;
  forms: string[];
  /** The forms that show the number, with `#`. */
  numbered: string[];
};

/**
 * What a text is made of, in every form: the names of its values; those that are not plurals as they
 * are written, such as `{day, date, short}`; its plurals; and the runs of words that people read.
 */
type Message = {
  values: Set<string>;
  /** The name of the value by what is written. */
  written: Map<string, string>;
  plurals: Plural[];
  words: string[];
  /** The values written as a date, and as a time. */
  dates: Set<string>;
  times: Set<string>;
  /** What a date or a time asks for and cannot have. */
  misasked: Set<string>;
};

/** Every problem with the texts of this web folder, one line each. */
export function findProblems(web: string): string[] {
  return [...languageProblems(join(web, "src", "languages")), ...codeProblems(web)];
}

function languageProblems(folder: string): string[] {
  const problems: string[] = [];
  // English first: the other languages are compared with it.
  const files = readdirSync(folder)
    .filter((file) => file.endsWith(".json") && file !== "en.json")
    .sort();
  const english = readLanguage(folder, "en.json", problems);
  for (const file of files) {
    const texts = readLanguage(folder, file, problems);
    if (english === undefined || texts === undefined) {
      continue;
    }
    for (const [name, message] of english) {
      const other = texts.get(name);
      if (!texts.has(name)) {
        problems.push(`${file} lacks ${name}`);
      } else if (message !== undefined && other !== undefined) {
        const [wanted, found] = [taken(message), taken(other)];
        if (wanted !== found) {
          problems.push(`${file}: ${name} takes ${found}, but en.json takes ${wanted}`);
        }
        // Without it, "1 tâches". The values may still agree, so this is a check of its own.
        for (const { value } of droppedPlurals(message, other)) {
          problems.push(`${file}: ${name} lacks a plural on {${value}}, which en.json has`);
        }
        // `{n}` for `{n, number}` would show a number that is not written as in the country.
        for (const problem of changedValues(message, other)) {
          problems.push(`${file}: ${name} ${problem}`);
        }
        const language = file.slice(0, -".json".length);
        for (const { value, form } of lostNumbers(message, other, language)) {
          problems.push(
            `${file}: ${name} lacks # in the form "${form}" of {${value}}, so the number is not shown`,
          );
        }
      }
    }
    for (const name of texts.keys()) {
      if (!english.has(name)) {
        problems.push(`${file} has ${name}, which en.json does not have`);
      }
    }
  }
  return problems;
}

function taken(message: Message): string {
  return (
    [...message.values]
      .sort()
      .map((value) => `{${value}}`)
      .join(", ") || "no value"
  );
}

/** The plurals of the English text that the other language has no plural for. */
function droppedPlurals(english: Message, other: Message): Plural[] {
  return english.plurals.filter(
    ({ value, type }) =>
      // A value that is gone altogether is reported as such.
      other.values.has(value) &&
      !other.plurals.some((plural) => plural.value === value && plural.type === type),
  );
}

/** What differs in the kind or the form of the values that both texts have. */
function changedValues(english: Message, other: Message): string[] {
  const plural = (message: Message, name: string) =>
    message.plurals.some(({ value }) => value === name);
  const lacking = [...english.written].filter(
    ([written, value]) =>
      !other.written.has(written) &&
      other.values.has(value) &&
      // `#` in a plural writes the number too: `lostNumbers` looks for it.
      !(isNumber(written, value) && plural(other, value)),
  );
  const added = [...other.written].filter(
    ([written, value]) =>
      !english.written.has(written) &&
      english.values.has(value) &&
      // Reported as a plural that is lacking.
      !(plural(english, value) && !plural(other, value)),
  );
  return [
    ...lacking.map(([written]) => `lacks ${written}`),
    ...added.map(([written]) => `has ${written}, which en.json does not have`),
  ];
}

/** Whether this is a value as it is, or as a number: what `#` in a plural can stand for. */
function isNumber(written: string, value: string): boolean {
  return written === `{${value}}` || written === `{${value}, number}`;
}

/**
 * The plural forms of the other language that lack the number, although English shows it for one of
 * their counts. A form for a single count may say it in words, as "a chore" does.
 */
function lostNumbers(
  english: Message,
  other: Message,
  language: string,
): { value: string; form: string }[] {
  return other.plurals.flatMap((plural) => {
    const used = counts.map((count) => formFor(plural, language, count));
    // The text may still show the number beside this plural.
    const beside = { ...other, plurals: other.plurals.filter((another) => another !== plural) };
    const lost = (form: string) => {
      const covered = counts.filter((count) => used[count] === form);
      if (form.startsWith("=") || plural.numbered.includes(form) || covered.length === 1) {
        return false;
      }
      // A form for none of these counts is for larger ones or for 1.5, as the English "other" is.
      return (covered.length > 0 ? covered : [Number.POSITIVE_INFINITY]).some(
        (count) =>
          showsNumber(english, "en", plural, count) &&
          !showsNumber(beside, language, plural, count),
      );
    };
    return plural.forms.filter(lost).map((form) => ({ value: plural.value, form }));
  });
}

/** Whether a text shows this count of what the plural is about, by itself or in a plural. */
function showsNumber(
  message: Message,
  language: string,
  { value, type }: Plural,
  count: number,
): boolean {
  return (
    [...message.written].some(([written, name]) => name === value && isNumber(written, name)) ||
    message.plurals.some(
      (plural) =>
        plural.value === value &&
        plural.type === type &&
        plural.numbered.includes(formFor(plural, language, count)),
    )
  );
}

/** The form that a plural has for this count. */
function formFor({ type, offset, forms }: Plural, language: string, count: number): string {
  const form = new Intl.PluralRules(language, { type }).select(count - offset);
  return [`=${count}`, form].find((name) => forms.includes(name)) ?? "other";
}

/** The texts of one file by name; a text that has a problem of its own is `undefined`. */
function readLanguage(
  folder: string,
  file: string,
  problems: string[],
): Map<string, Message | undefined> | undefined {
  const language = file.slice(0, -".json".length);
  if (!isLanguageCode(language)) {
    problems.push(`${file} is not named after a language code, such as es.json or pt-BR.json`);
    return undefined;
  }
  // The app looks a language up by this name, such as `pt-BR` and not `pt-br`.
  const [usual] = Intl.getCanonicalLocales(language);
  if (usual !== language) {
    problems.push(`${file} must be named ${usual}.json`);
    return undefined;
  }
  if (directionOf(language) === "rtl") {
    const name = new Intl.DisplayNames(["en"], { type: "language" }).of(language);
    problems.push(`${file}: ${name} is written from right to left, which the app cannot show yet`);
    return undefined;
  }
  let texts: unknown;
  try {
    texts = JSON.parse(readFileSync(join(folder, file), "utf8"));
  } catch (error) {
    problems.push(`${file} cannot be read: ${(error as Error).message}`);
    return undefined;
  }
  if (typeof texts !== "object" || texts === null || Array.isArray(texts)) {
    problems.push(`${file} does not hold texts by their names`);
    return undefined;
  }
  return new Map(
    Object.entries(texts).map(([name, text]) => [
      name,
      readText(text, language, `${file}: ${name}`, problems),
    ]),
  );
}

function isLanguageCode(code: string): boolean {
  const names = new Intl.DisplayNames(["en"], { type: "language", fallback: "none" });
  try {
    // `spanish` has the form of a code, but no language has it.
    return names.of(code) !== undefined;
  } catch {
    // Not even the form of a code, such as `es_ES`.
    return false;
  }
}

/** Whether a language is written from left to right, `ltr`, or from right to left, `rtl`. */
function directionOf(language: string): string | undefined {
  // Newer than the types that TypeScript has. Older versions of Node have it as a property.
  type Direction = { direction: string };
  const locale = new Intl.Locale(language) as Intl.Locale & {
    getTextInfo?: () => Direction;
    textInfo?: Direction;
  };
  return (locale.getTextInfo?.() ?? locale.textInfo)?.direction;
}

function readText(
  text: unknown,
  language: string,
  place: string,
  problems: string[],
): Message | undefined {
  if (typeof text !== "string" || text.trim() === "") {
    problems.push(`${place} ${typeof text === "string" ? "is empty" : "is not a text"}`);
    return undefined;
  }
  const message: Message = {
    values: new Set(),
    written: new Map(),
    plurals: [],
    words: [],
    dates: new Set(),
    times: new Set(),
    misasked: new Set(),
  };
  try {
    readMessage(text, language);
    // As it is written: what the app reads has `::jmm` replaced by the clock of the language.
    collect(parse(text, { ignoreTag: true }), message);
  } catch (error) {
    problems.push(`${place} cannot be read: ${(error as Error).message}`);
    return undefined;
  }
  // French sets these apart with a space, at which a line must not break. Only the words: a
  // format, such as `::compact-short`, has its own punctuation.
  if (language === "fr" && message.words.some((words) => / [»:;!?]|« /.test(words))) {
    problems.push(`${place} has an ordinary space beside « » : ; ! or ?; write \\u00a0 or \\u202f`);
  }
  for (const problem of message.misasked) {
    problems.push(`${place}: ${problem}`);
  }
  for (const value of message.dates) {
    if (message.times.has(value)) {
      problems.push(`${place}: {${value}} cannot be both a date and a time`);
    }
  }
  for (const plural of message.plurals) {
    for (const form of missingForms(plural, language)) {
      problems.push(`${place} lacks the plural form "${form}" of {${plural.value}}`);
    }
  }
  return message;
}

function collect(elements: MessageFormatElement[], message: Message): void {
  for (const element of elements) {
    if (element.type === TYPE.literal) {
      message.words.push(element.value);
      continue;
    }
    if (element.type === TYPE.pound) {
      continue;
    }
    if (element.type === TYPE.tag) {
      collect(element.children, message);
      continue;
    }
    message.values.add(element.value);
    if (element.type === TYPE.date || element.type === TYPE.time) {
      // A named form, such as `short`, holds only what fits.
      const skeleton = typeof element.style === "object" ? (element.style?.pattern ?? "") : "";
      if (element.type === TYPE.date) {
        message.dates.add(element.value);
        if (timeFields.test(skeleton)) {
          message.misasked.add(`{${element.value}} is a date, which has no time or time zone`);
        }
      } else {
        message.times.add(element.value);
        if (dateFields.test(skeleton)) {
          message.misasked.add(`{${element.value}} is a time, which has no date`);
        } else if (skeleton !== "" && !hourFields.test(skeleton)) {
          message.misasked.add(`{${element.value}} is a time, which needs an hour`);
        }
      }
    }
    if (element.type === TYPE.plural) {
      message.plurals.push({
        value: element.value,
        type: element.pluralType ?? "cardinal",
        offset: element.offset,
        forms: Object.keys(element.options),
        numbered: Object.entries(element.options)
          .filter(([, { value }]) => value.some((part) => part.type === TYPE.pound))
          .map(([form]) => form),
      });
    } else if (element.type === TYPE.select) {
      message.written.set(`{${element.value}, select}`, element.value);
    } else {
      message.written.set(printAST([element]), element.value);
    }
    if (element.type === TYPE.plural || element.type === TYPE.select) {
      for (const option of Object.values(element.options)) {
        collect(option.value, message);
      }
    }
  }
}

/** The forms that the language uses for some count, and that the text does not have. */
function missingForms(plural: Plural, language: string): Set<string> {
  const rules = new Intl.PluralRules(language, { type: plural.type });
  const missing = new Set<string>();
  for (const count of counts) {
    const form = rules.select(count - plural.offset);
    if (!plural.forms.includes(`=${count}`) && !plural.forms.includes(form)) {
      missing.add(form);
    }
  }
  return missing;
}

function codeProblems(web: string): string[] {
  const names = textNames(join(web, "src", "languages", "en.json"));
  return readdirSync(join(web, "src"), { recursive: true, encoding: "utf8" })
    .filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file))
    .sort()
    .flatMap((file) => {
      const path = join(web, "src", file);
      // With `/` on every system.
      const name = relative(web, path).split(sep).join("/");
      return fileProblems(name, readFileSync(path, "utf8"), names);
    });
}

function textNames(english: string): Set<string> {
  try {
    return new Set(Object.keys(JSON.parse(readFileSync(english, "utf8"))));
  } catch {
    // The check of the languages says what is wrong with the file.
    return new Set();
  }
}

function fileProblems(name: string, source: string, names: Set<string>): string[] {
  const { program, errors } = parseSync(name, source);
  if (errors.length > 0) {
    return [`${name} cannot be read: ${errors[0]?.message}`];
  }
  const found: { start: number; problem: string }[] = [];
  const refuse = (node: ESTree.Node | null, where: string) => {
    for (const { start, words } of literals(node)) {
      found.push({ start, problem: `hard-coded text ${where}: ${JSON.stringify(words)}` });
    }
  };
  const children = (node: ESTree.JSXElement | ESTree.JSXFragment) => {
    for (const child of node.children) {
      if (child.type === "JSXExpressionContainer") {
        refuse(child, "between tags");
      }
    }
  };
  new Visitor({
    MemberExpression(node) {
      // A type, such as `Intl.NumberFormatOptions`, is not a member expression.
      if (name === "src/formats.ts" || node.property.type !== "Identifier") {
        return;
      }
      const { object, property, start } = node;
      if (object.type === "Identifier" && object.name === "Intl") {
        if (formatters.includes(property.name)) {
          found.push({ start, problem: `Intl.${property.name} belongs in formats.ts` });
        }
      } else if (formatting.test(property.name)) {
        found.push({ start: property.start, problem: `${property.name} belongs in formats.ts` });
      }
    },
    JSXOpeningElement(node) {
      // A component of ours, such as `<Page>`, rather than an element of HTML.
      const component = node.name.type !== "JSXIdentifier" || /^[A-Z]/.test(node.name.name);
      for (const attribute of node.attributes) {
        if (attribute.type !== "JSXAttribute" || attribute.name.type !== "JSXIdentifier") {
          continue;
        }
        const { value } = attribute;
        // A component takes the name of a text, as in `title="today.title"`, and looks it up.
        const named =
          component &&
          value?.type === "Literal" &&
          names.has(String((value as ESTree.StringLiteral).value));
        if (!named && spoken.includes(attribute.name.name)) {
          refuse(value, `in ${attribute.name.name}`);
        }
      }
    },
    JSXElement: children,
    JSXFragment: children,
  }).visit(program);
  return found
    .sort((a, b) => a.start - b.start)
    .map(
      ({ start, problem }) => `${name}:${source.slice(0, start).split("\n").length}: ${problem}`,
    );
}

/**
 * The strings written in an expression that can end up as its value. What is given to a function,
 * such as the name of a text, is not looked at.
 */
function literals(node: ESTree.Node | null): { start: number; words: string }[] {
  const written = (words: string, start: number) =>
    words.trim() === "" ? [] : [{ start, words: words.trim() }];
  switch (node?.type) {
    case "Literal":
      return typeof node.value === "string" ? written(node.value, node.start) : [];
    case "TemplateLiteral":
      return [
        ...node.quasis.flatMap((quasi) => written(quasi.value.raw, quasi.start)),
        ...node.expressions.flatMap(literals),
      ];
    case "JSXExpressionContainer":
      return node.expression.type === "JSXEmptyExpression" ? [] : literals(node.expression);
    case "ConditionalExpression":
      return [...literals(node.consequent), ...literals(node.alternate)];
    case "LogicalExpression":
      // The left side of `&&` is only a condition.
      return [...(node.operator === "&&" ? [] : literals(node.left)), ...literals(node.right)];
    case "BinaryExpression":
      return node.operator === "+"
        ? [...literals(node.left as ESTree.Node), ...literals(node.right)]
        : [];
    case "ParenthesizedExpression":
    case "TSAsExpression":
    case "TSSatisfiesExpression":
    case "TSNonNullExpression":
      return literals(node.expression);
    default:
      return [];
  }
}
