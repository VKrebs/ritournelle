// The rules of our own for `stylelint.config.js`: what no rule of stylelint checks.
import { readFileSync } from "node:fs";
import { basename, join } from "node:path";
import stylelint, { type Rule } from "stylelint";

const tokens = join(import.meta.dirname, "..", "src", "styles", "tokens.css");

/** The only styles whose names every component sees. */
const shared = ["tokens.css", "base.css"];

/** The phone and everything wider: the two sides of one line. */
const widths = ["(width < 720px)", "(width >= 720px)"];

/** Under this height the navigation of a phone no longer stays on the screen. */
const heights = ["(height < 400px)"];

type Root = Parameters<ReturnType<Rule>>[0];
type Refuse = (node: Parameters<typeof stylelint.utils.report>[0]["node"], message: string) => void;

function plugin(name: string, check: (root: Root, refuse: Refuse) => void) {
  const ruleName = `ritournelle/${name}`;
  const run =
    (enabled: boolean): ReturnType<Rule> =>
    (root, result) => {
      if (enabled) {
        check(root, (node, message) =>
          stylelint.utils.report({ ruleName, result, node, message: `${message} (${ruleName})` }),
        );
      }
    };
  return stylelint.createPlugin(ruleName, Object.assign(run, { ruleName, messages: {} }) as Rule);
}

export default [
  // A misspelt variable would silently do nothing.
  plugin("known-variables", (root, refuse) => {
    const declared = readFileSync(tokens, "utf8").matchAll(/^\s*(--[\w-]+)\s*:/gm);
    const known = new Set([...declared].map(([, name]) => name));
    root.walkDecls((declaration) => {
      for (const [, name] of declaration.value.matchAll(/var\(\s*(--[^\s,)]+)/g)) {
        if (name !== undefined && !known.has(name)) {
          refuse(declaration, `tokens.css has no variable ${name}`);
        }
      }
    });
  }),
  // A variable made in a component would be a way around the tokens.
  plugin("variables-in-tokens", (root, refuse) => {
    root.walkDecls(/^--/, (declaration) => {
      refuse(declaration, `${declaration.prop} belongs in tokens.css`);
    });
  }),
  // Outside another rule, `&` is the whole page.
  plugin("nested-ampersand", (root, refuse) => {
    root.walkRules(/&/, (rule) => {
      // The types of the parents do not fit each other, so only what is read is named.
      type Parent = { type: string; parent?: Parent } | undefined;
      for (let parent = rule.parent as Parent; parent; parent = parent.parent) {
        if (parent.type === "rule") {
          return;
        }
      }
      refuse(rule, "`&` stands for a rule around it, and there is none");
    });
  }),
  plugin("screen-widths", (root, refuse) => {
    root.walkAtRules("media", (query) => {
      if (query.params.includes("width") && !widths.includes(query.params)) {
        refuse(query, `a screen width is ${widths.join(" or ")}, not ${query.params}`);
      } else if (query.params.includes("height") && !heights.includes(query.params)) {
        refuse(query, `a screen height is ${heights.join(" or ")}, not ${query.params}`);
      }
    });
  }),
  plugin("modules", (root, refuse) => {
    const file = root.source?.input.file;
    if (file && !file.endsWith(".module.css") && !shared.includes(basename(file))) {
      refuse(root, `name it ${basename(file, ".css")}.module.css, so that its names stay its own`);
    }
  }),
];
