// Writes `src/common-passwords.txt`: the most used passwords that are long enough for the app, which
// refuses them. Run it only to change the list: `node scripts/common-passwords.ts`.
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
import { join } from "node:path";

/** One state of the project, so that the script always gives the same list. */
const project = "danielmiessler/SecLists";
const commit = "e867fc0b911d71645f081e66070e0bae35ba6a94";
/** The most used first. Of another list there, one in ten was the name of a person. */
const file = "Passwords/Common-Credentials/Pwdb_top-1000000.txt";
const fingerprint = "e9a88f67aafe65496682dc374559ee714e978bee50314767494c3e37a18c9fc8";

const least = 16;
const most = 2000;

async function load(path: string): Promise<string> {
  const answer = await fetch(`https://raw.githubusercontent.com/${project}/${commit}/${path}`);
  if (!answer.ok) {
    throw new Error(`${path}: ${answer.status}`);
  }
  return answer.text();
}

/** Plain signs, and nothing that names someone: no address, no first name with a last name. */
function isWanted(password: string): boolean {
  return (
    password.length >= least &&
    /^[!-~]+$/.test(password) &&
    !/[@/]/.test(password) &&
    !/^[a-z]{3,}[._][a-z]{4,}\d*$/.test(password)
  );
}

const text = await load(file);
const found = createHash("sha256").update(text).digest("hex");
if (found !== fingerprint) {
  throw new Error(`${file} is not the file that was looked at: ${found}`);
}
const licence = (await load("LICENSE"))
  .split("\n")
  .filter((line) => line.trim() !== "")
  .join("\n");
// In small letters, as the app compares them.
const passwords = [...new Set(text.split(/\r?\n/).map((line) => line.toLowerCase()))]
  .filter(isWanted)
  .slice(0, most);
// Up to the first empty line it is the notice, which has to go with every copy.
const notice = `From SecLists, https://github.com/${project}, ${file}, commit ${commit}.
The ${most} most used passwords of ${least} characters or more, in small letters.
${licence}`;
writeFileSync(
  join(import.meta.dirname, "..", "src", "common-passwords.txt"),
  `${notice}\n\n${passwords.join("\n")}\n`,
);
