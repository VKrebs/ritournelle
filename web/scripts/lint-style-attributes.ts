// Part of `npm run lint`. A file of its own, for the same reason as `lint-texts.ts`.
import { join } from "node:path";
import { findStyleAttributes } from "./check-style-attributes.ts";

// Another folder can be named, for the tests.
const problems = findStyleAttributes(process.argv[2] ?? join(import.meta.dirname, ".."));
for (const problem of problems) {
  console.error(problem);
}
process.exitCode = problems.length > 0 ? 1 : 0;
