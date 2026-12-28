// Run by `lint-style-attributes.ts`. A look written in a `style` attribute passes by the tokens and
// by the style rules. Code may only hand values to a style, through custom properties such as
// `style={{ "--member": colour }}`; the style file decides what they change.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { type ESTree, parseSync, Visitor } from "vite";

/** Every `style` in the program code of this web folder that does more than that, one line each. */
export function findStyleAttributes(web: string): string[] {
  return readdirSync(join(web, "src"), { recursive: true, encoding: "utf8" })
    .filter((file) => file.endsWith(".tsx"))
    .sort()
    .flatMap((file) => {
      const path = join(web, "src", file);
      // With `/` on every system.
      return fileProblems(relative(web, path).split(sep).join("/"), readFileSync(path, "utf8"));
    });
}

function fileProblems(name: string, source: string): string[] {
  const { program, errors } = parseSync(name, source);
  if (errors.length > 0) {
    return [`${name} cannot be read: ${errors[0]?.message}`];
  }
  const found: number[] = [];
  new Visitor({
    JSXAttribute(node) {
      if (node.name.type === "JSXIdentifier" && node.name.name === "style") {
        const { value } = node;
        if (value?.type !== "JSXExpressionContainer" || !onlyVariables(value.expression)) {
          found.push(node.start);
        }
      }
    },
    JSXSpreadAttribute(node) {
      if (!spreadIsFine(node.argument)) {
        found.push(node.start);
      }
    },
  }).visit(program);
  return found.map(
    (start) =>
      `${name}:${source.slice(0, start).split("\n").length}: style may only set custom properties, such as "--member"`,
  );
}

/** What an expression can turn out to be, without the wrappers that only say something of it. */
function outcomes(node: ESTree.Node): ESTree.Node[] {
  switch (node.type) {
    case "ConditionalExpression":
      return [...outcomes(node.consequent), ...outcomes(node.alternate)];
    case "LogicalExpression":
      // The left side of `&&` is only a condition.
      return [...(node.operator === "&&" ? [] : outcomes(node.left)), ...outcomes(node.right)];
    case "ParenthesizedExpression":
    case "TSAsExpression":
    case "TSSatisfiesExpression":
    case "TSNonNullExpression":
      return outcomes(node.expression);
    default:
      return [node];
  }
}

/** The name of a property, when it is written out. */
function writtenKey({
  key,
  computed,
}: ESTree.ObjectPropertyKind & { type: "Property" }): string | undefined {
  if (key.type === "Literal") {
    return String(key.value);
  }
  return !computed && key.type === "Identifier" ? key.name : undefined;
}

/** Whether every key that this style can have is written out and is a custom property. */
function onlyVariables(style: ESTree.Node): boolean {
  return outcomes(style).every(
    (outcome) =>
      (outcome.type === "Identifier" && outcome.name === "undefined") ||
      (outcome.type === "ObjectExpression" &&
        outcome.properties.every((property) =>
          property.type === "SpreadElement"
            ? onlyVariables(property.argument)
            : (writtenKey(property)?.startsWith("--") ?? false),
        )),
  );
}

/**
 * The same for `{...{ style: … }}`. Only objects written here can be followed: what a variable
 * holds, as in `{...props}`, is not seen.
 */
function spreadIsFine(spread: ESTree.Node): boolean {
  return outcomes(spread).every(
    (outcome) =>
      outcome.type !== "ObjectExpression" ||
      outcome.properties.every((property) => {
        if (property.type === "SpreadElement") {
          return spreadIsFine(property.argument);
        }
        return writtenKey(property) !== "style" || onlyVariables(property.value);
      }),
  );
}
