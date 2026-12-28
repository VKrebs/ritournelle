import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { findStyleAttributes } from "./check-style-attributes.ts";

/** A web folder with this component under `src/parts`. */
function folder(source: string): string {
  const top = mkdtempSync(join(tmpdir(), "ritournelle-check-"));
  mkdirSync(join(top, "src", "parts"), { recursive: true });
  writeFileSync(join(top, "src", "parts", "Band.tsx"), source);
  return top;
}

/** What is refused in an element with these attributes, written on line 2. */
function refused(attributes: string): string[] {
  return findStyleAttributes(
    folder(`export const Band = (props) => (\n  <div ${attributes} />\n);`),
  );
}

const problem = 'src/parts/Band.tsx:2: style may only set custom properties, such as "--member"';

test("accepts custom properties, and elements without a style", () => {
  for (const attributes of [
    "",
    'className="a"',
    'style={{ "--member": props.colour, "--width": props.width }}',
    'style={{ "--member": props.colour } as CSSProperties}',
    'style={props.late ? { "--member": "a" } : undefined}',
    'style={props.late && { "--member": "a" }}',
    "style={{}}",
    'style={{ ...{ "--member": "a" } }}',
    '{...{ style: { "--member": "a" }, id: "b" }}',
    "{...props}",
  ]) {
    assert.deepEqual(refused(attributes), [], attributes);
  }
});

test("refuses a style written in the code, naming the file and the line", () => {
  for (const attributes of [
    'style={{ color: "#c00", marginLeft: 13 }}',
    'style={{ "--member": "a", color: "red" }}',
    "style={{ color }}",
    'style="color: red"',
    "style={props.style}",
    "style={{ ...props.style }}",
    "style={{ [props.name]: 1 }}",
    "style={props.late ? { color: 1 } : undefined}",
    "style={props.late ? props.style : undefined}",
    "style={props.style ?? {}}",
    "style",
    '{...{ style: { color: "red" } }}',
    "{...{ style: props.style }}",
    "{...{ style }}",
    '{...{ ["style"]: { color: 1 } }}',
    "{...(props.late && { style: { color: 1 } })}",
    '{...{ ...{ style: { color: "red" } } }}',
  ]) {
    assert.deepEqual(refused(attributes), [problem], attributes);
  }
});

test("refuses a style given to a component too", () => {
  const top = folder("export const Band = () => <Page style={{ top: 1 }} />;");
  assert.equal(findStyleAttributes(top).length, 1);
});

test("refuses program code that cannot be read", () => {
  const [found] = findStyleAttributes(folder("export const = ;"));
  assert.match(found ?? "", /^src\/parts\/Band\.tsx cannot be read: /);
});

/** Runs the check as `npm run lint` does, on another web folder. */
function command(web: string) {
  const entry = join(import.meta.dirname, "lint-style-attributes.ts");
  return spawnSync(process.execPath, [entry, web], { encoding: "utf8" });
}

test("the command fails and prints each problem, and is silent otherwise", () => {
  const good = command(folder("export const Band = () => <div />;"));
  assert.deepEqual([good.status, good.stderr], [0, ""]);
  const bad = command(folder("export const Band = () => <div style={{ top: 1 }} />;"));
  assert.equal(bad.status, 1);
  assert.match(bad.stderr, /^src\/parts\/Band\.tsx:1: style may only /);
});
