// Which files of the built page the service worker keeps on the device, and the version that
// their content gives. `vite.config.ts` puts this into the worker.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

export type Kept = { version: string; files: { url: string; integrity: string }[] };

const sha256 = (content: string | Buffer) => createHash("sha256").update(content).digest("base64");

/** A typeface for another alphabet than plain Latin: kept when first used. */
const otherAlphabet = (url: string) => url.endsWith(".woff2") && !url.includes("-latin-wght-");

/** The list of common passwords: only whoever chooses a password needs it, and loads it then. */
const commonPasswords = (url: string) => /^\/assets\/common-passwords-[^/]+\.txt$/.test(url);

export function keptFiles(folder: string): Kept {
  const files = readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(folder, join(entry.parentPath, entry.name)).split(sep).join("/"))
    .map((name) => `/${name}`)
    .filter((url) => url !== "/service-worker.js" && !otherAlphabet(url) && !commonPasswords(url))
    .sort()
    .map((url) => ({ url, integrity: `sha256-${sha256(readFileSync(join(folder, url)))}` }));
  return { version: sha256(JSON.stringify(files)), files };
}
