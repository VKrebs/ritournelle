// Run by `lint-texts.ts`. Refuses languages that are incomplete or broken, texts written in the
// program code, and dates and numbers formatted there, outside `formats.ts`. Biome's `noJsxLiterals` refuses plain words between tags; attributes, and
// strings in `{…}` between tags, are refused here. Its `noStrings` option cannot do the latter: it
// also refuses the name in `text("today.empty")`.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { type MessageFormatElement, TYPE } from "@formatjs/icu-messageformat-parser";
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

type Plural = { value: string; type: Intl.PluralRuleType; offset: number; forms: string[] };

/**
 * What a text is made of: the names of its values, its plural forms, and the runs of words that
 * people read, in every form.
 */
type Message = { values: Set<string>; plurals: Plural[]; words: string[] };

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
  const message: Message = { values: new Set(), plurals: [], words: [] };
  try {
    collect(readMessage(text, language).getAst(), message);
  } catch (error) {
    problems.push(`${place} cannot be read: ${(error as Error).message}`);
    return undefined;
  }
  // French sets these apart with a space, at which a line must not break. Only the words: a
  // format, such as `::compact-short`, has its own punctuation.
  if (language === "fr" && message.words.some((words) => / [»:;!?]|« /.test(words))) {
    problems.push(`${place} has an ordinary space beside « » : ; ! or ?; write \\u00a0 or \\u202f`);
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
    if (element.type === TYPE.plural) {
      message.plurals.push({
        value: element.value,
        type: element.pluralType ?? "cardinal",
        offset: element.offset,
        forms: Object.keys(element.options),
      });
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
