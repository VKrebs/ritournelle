// The command of `npm run lint`. A file of its own, so that running it can never mean only loading
// it: not every Node version tells a module whether it was the one run.
import { join } from "node:path";
import { findProblems } from "./check-texts.ts";

// Another folder can be named, for the tests.
const problems = findProblems(process.argv[2] ?? join(import.meta.dirname, ".."));
for (const problem of problems) {
  console.error(problem);
}
process.exitCode = problems.length > 0 ? 1 : 0;
