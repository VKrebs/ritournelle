// What `npm run lint` refuses in a style file, tried on the real configuration.
import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import stylelint from "stylelint";

const web = join(import.meta.dirname, "..");

/** What is refused in a style file of this name under `src`, one `line rule` each. */
async function refused(code: string, file = "parts/Example.module.css"): Promise<string[]> {
  const { results } = await stylelint.lint({
    code,
    codeFilename: join(web, "src", file),
    configBasedir: web,
    configFile: join(web, "stylelint.config.js"),
  });
  const [result] = results;
  assert.ok(result, `${file} was not checked`);
  assert.deepEqual(result.invalidOptionWarnings, []);
  return result.warnings.map(({ line, rule }) => `${line} ${rule}`).sort();
}

/** Each declaration or rule, alone in a component's style, must be refused. */
async function refusesEach(rules: string[]): Promise<void> {
  for (const rule of rules) {
    assert.notDeepEqual(await refused(`${rule}\n`), [], `accepted: ${rule}`);
  }
}

const inRule = (declarations: string[]) =>
  declarations.map((declaration) => `.example { ${declaration}; }`);

test("accepts a style that takes every value from the tokens", async () => {
  const code = `.example {
  display: flex;
  flex: 1;
  width: 100%;
  margin: 0 auto;
  margin-inline-start: var(--space-2);
  padding: var(--space-2) var(--space-4);
  border: var(--stroke) solid var(--edge);
  border-inline-start: none;
  border-radius: var(--radius);
  max-width: var(--width);
  min-height: var(--touch);
  color: currentColor;
  background: transparent;
  font: inherit;
  font-family: var(--font-hand);
  font-size: var(--size-2);
  font-weight: var(--weight-hand);
  line-height: var(--leading-hand);
  text-align: start;
}

.example:hover > .part {
  color: var(--ink);

  &:focus-visible {
    color: inherit;
  }
}

@media (width < 720px) {
  .example {
    padding: 0;
  }
}

@media (width >= 720px) {
  .part {
    padding: var(--gutter);
  }
}
`;
  assert.deepEqual(await refused(code), []);
});

test("names the line and the rule", async () => {
  assert.deepEqual(await refused(".example {\n  color: #fff;\n}\n"), [
    "2 color-no-hex",
    "2 scale-unlimited/declaration-strict-value",
  ]);
});

test("refuses a literal colour", async () => {
  await refusesEach(
    inRule([
      "color: #fff",
      "color: red",
      "color: CanvasText",
      "background: rgb(0 0 0)",
      "background-color: hsl(0 0% 0%)",
      "border: var(--stroke) solid red",
      "outline-color: color-mix(in srgb, var(--ink), var(--board))",
      "text-decoration-color: light-dark(black, white)",
      "fill: oklch(0 0 0)",
    ]),
  );
});

test("refuses a literal size, spacing or radius", async () => {
  await refusesEach(
    inRule([
      "width: 200px",
      "min-height: 44px",
      "margin: var(--space-1) 8px",
      "padding-inline: 1rem",
      "gap: 1em",
      "inset-block-start: 4vw",
      "border-radius: 50%",
      "border-width: thin",
      "font-size: 18px",
      "font-size: large",
      "font-size: 120%",
      "letter-spacing: 0.5px",
      "transform: translateX(calc(var(--space-1) + 2px))",
    ]),
  );
});

test("refuses a literal typeface, weight or line height", async () => {
  await refusesEach(
    inRule([
      "font-family: Arial",
      "font-weight: 500",
      "font-weight: bold",
      "line-height: 2",
      "font: 500 var(--size-4) var(--font-text)",
    ]),
  );
});

test("refuses a variable that tokens.css does not have", async () => {
  for (const value of ["var(--inc)", "var(--inc, var(--ink))", "var(--ink, var(--inc))"]) {
    assert.deepEqual(await refused(`.example {\n  color: ${value};\n}\n`), [
      "2 ritournelle/known-variables",
    ]);
  }
  assert.deepEqual(await refused(".example {\n  font-weight: var(--weight, 500);\n}\n"), [
    "2 ritournelle/known-variables",
  ]);
});

test("refuses a variable made outside tokens.css", async () => {
  assert.deepEqual(await refused(".example {\n  --weight-text: 500;\n}\n"), [
    "2 ritournelle/variables-in-tokens",
  ]);
});

test("refuses a rule that reaches other components", async () => {
  await refusesEach(
    [
      "h1",
      "*",
      "#name",
      ":global(.name)",
      ".example :global(.name)",
      ".example h1",
      ".example > *",
      ".example, p",
      ":root",
      "html.example",
      "[hidden]",
      ":focus-visible",
      "::placeholder",
    ].map((selector) => `${selector} { display: none; }`),
  );
  await refusesEach([
    ":global { .name { display: none; } }",
    ".example { composes: name from global; }",
    '@import "other.css";',
    "@font-face { font-family: var(--font-text); }",
  ]);
});

test("refuses left and right", async () => {
  await refusesEach(
    inRule([
      "margin-left: 0",
      "padding-right: 0",
      "left: 0",
      "right: 0",
      "border-left: none",
      "border-top-right-radius: 0",
      "text-align: left",
      "float: right",
      "justify-content: left",
      "margin: 0 0 0 auto",
      "padding: 0 0 0 var(--space-2)",
      "inset: 0 0 0 auto",
    ]),
  );
});

test("refuses !important", async () => {
  assert.deepEqual(await refused(".example {\n  display: none !important;\n}\n"), [
    "2 declaration-no-important",
  ]);
});

test("refuses another screen width", async () => {
  for (const query of [
    "(width < 721px)",
    "(width <= 720px)",
    "(width > 720px)",
    "(min-width: 720px)",
    "(max-width: 719px)",
    "screen and (width >= 900px)",
    "(400px < width < 720px)",
    "(device-width < 720px)",
  ]) {
    assert.deepEqual(
      await refused(`@media ${query} {\n  .example {\n    padding: 0;\n  }\n}\n`),
      ["1 ritournelle/screen-widths"],
      query,
    );
  }
});

test("takes one screen height, the one under which the navigation no longer sticks", async () => {
  const at = (query: string) =>
    refused(`@media ${query} {\n  .example {\n    padding: 0;\n  }\n}\n`);
  assert.deepEqual(await at("(height < 400px)"), []);
  for (const query of [
    "(height < 401px)",
    "(height <= 400px)",
    "(height >= 400px)",
    "(max-height: 399px)",
    "(width < 720px) and (height < 400px)",
    "(device-height < 400px)",
  ]) {
    assert.deepEqual(await at(query), ["1 ritournelle/screen-widths"], query);
  }
});

test("refuses a style file that is neither a module nor one of the two shared files", async () => {
  assert.deepEqual(await refused(".example {\n  display: none;\n}\n", "parts/Example.css"), [
    "1 ritournelle/modules",
  ]);
});

test("lets tokens.css give the values", async () => {
  const code = `:root {
  --ink: light-dark(#1b2422, #eef0ea);
  --size-1: 3rem;
  --weight-text: 400;
  --font-text: "Inter Variable", system-ui, sans-serif;
}

@media (width < 720px) {
  :root {
    --size-1: 2.5rem;
  }
}
`;
  assert.deepEqual(await refused(code, "styles/tokens.css"), []);
});

test("lets base.css style plain elements, with values from the tokens only", async () => {
  const code = `*,
*::before {
  box-sizing: border-box;
}

h1 {
  margin: 0;
}
`;
  assert.deepEqual(await refused(code, "styles/base.css"), []);
  assert.deepEqual(await refused("h1 {\n  margin: 8px;\n}\n", "styles/base.css"), [
    "2 declaration-property-unit-allowed-list",
  ]);
});

test("refuses words written in a style, which nobody translates", async () => {
  await refusesEach(
    inRule([
      'content: "Late"',
      "content: attr(title)",
      'content: "" / "Late"',
      "content: counter(a)",
    ]),
  );
  await refusesEach(['h1::after { content: "Late"; }']);
  assert.deepEqual(await refused('.example::before {\n  content: "";\n}\n'), []);
  assert.deepEqual(await refused(".example::before {\n  content: none;\n}\n"), []);
});

test("refuses ways around the tokens and around the component", async () => {
  await refusesEach([
    "@value main: #ff0000;",
    "@scope (.example) { .part { display: none; } }",
    "& { display: none; }",
    ".example, & .part { display: none; }",
    "@media (width < 720px) { & { display: none; } }",
    '.example { composes: name from "./Other.module.css"; }',
  ]);
});

test("refuses shadows, font variations and a removed outline", async () => {
  await refusesEach(
    inRule([
      "box-shadow: none",
      "-webkit-box-shadow: none",
      "text-shadow: 0 0 var(--ink)",
      'font-variation-settings: "wght" 500',
      "outline: none",
      "outline: 0",
      "outline-style: none",
      "outline-width: 0",
    ]),
  );
});

test("refuses the browser's own widths and colours in borders, outlines and lines", async () => {
  await refusesEach(
    inRule([
      "border: thin solid var(--ink)",
      "border-block-start: medium solid var(--ink)",
      "border-inline: var(--stroke) solid CanvasText",
      "border-style: solid; border-width: thick",
      "outline: thick solid var(--ink)",
      "outline: var(--outline) solid highlight",
      "outline-color: ButtonText",
      "text-decoration: underline thick",
      "text-decoration: underline LinkText",
      "text-decoration-thickness: thin",
    ]),
  );
});

test("leaves multipliers in calc and local composes alone", async () => {
  const code = `.example {
  padding: calc(var(--space-2) * 3);
  margin: 0 calc(-1 * var(--space-1));
  outline: var(--outline) solid var(--ink);
  border: var(--stroke) solid var(--edge);
  text-decoration: underline var(--edge);
}

.part {
  composes: example;

  & + & {
    padding: 0;
  }
}
`;
  assert.deepEqual(await refused(code), []);
});

test("lets tokens.css bring the typefaces", async () => {
  const code = '@import "@fontsource-variable/inter/wght.css";\n';
  assert.deepEqual(await refused(code, "styles/tokens.css"), []);
  assert.deepEqual(await refused(code, "styles/base.css"), ["1 at-rule-disallowed-list"]);
});
