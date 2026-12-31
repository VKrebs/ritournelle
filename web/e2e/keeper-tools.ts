// What the tests of the keeper share: what a device keeps, and what stands between it and the server.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { type BrowserContext, expect, type Page } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import {
  type Answer,
  type Asked,
  type Between,
  keeperOf,
  lilas,
  openKeeper,
  type Server,
} from "./households.ts";

/** What a screen shows of the household, without the identifiers, which are random. */
export const seen = (opened: unknown) => {
  const { name, timeZone, firstDay, members, unread } = opened as Household;
  const people = members.map(({ name, manager }) => ({ name, manager }));
  return { name, timeZone, firstDay, members: people, unread };
};
export const home = {
  name: "Rue des Lilas",
  timeZone: "Europe/Paris",
  firstDay: 1,
  members: [{ name: "Léa", manager: true }],
  unread: [],
};

/** What the browser keeps, as bytes. */
export function keptBytes(page: Page): Promise<number[] | null> {
  return page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const opening = indexedDB.open("ritournelle");
        opening.onerror = () => reject(opening.error);
        opening.onsuccess = () => {
          const database = opening.result;
          const reading = database.transaction("kept").objectStore("kept").get("member");
          reading.onerror = () => reject(reading.error);
          reading.onsuccess = () => {
            database.close();
            resolve(reading.result === undefined ? null : [...reading.result]);
          };
        };
      }),
  );
}

/** Puts these bytes there, or nothing. */
export function changeKept(page: Page, bytes: number[] | null): Promise<void> {
  return page.evaluate(
    (bytes) =>
      new Promise((resolve, reject) => {
        const opening = indexedDB.open("ritournelle");
        opening.onerror = () => reject(opening.error);
        opening.onsuccess = () => {
          const database = opening.result;
          const writing = database.transaction("kept", "readwrite");
          const store = writing.objectStore("kept");
          bytes === null ? store.delete("member") : store.put(new Uint8Array(bytes), "member");
          writing.onerror = () => reject(writing.error);
          writing.oncomplete = () => {
            database.close();
            resolve();
          };
        };
      }),
    bytes,
  );
}

/** Adds a member by name, as another device of the household could: no page can do it yet. */
export async function addMember(page: Page, name: string): Promise<void> {
  const built = join(import.meta.dirname, "..", "..", "target", "vectors", "pkg");
  expect(existsSync(built), "Run `cargo xtask check`, which builds what this test loads.").toBe(
    true,
  );
  await page.route("**/vectors/*", (route) => {
    const file = new URL(route.request().url()).pathname.split("/").pop() ?? "";
    const contentType = file.endsWith(".wasm") ? "application/wasm" : "text/javascript";
    return route.fulfill({ body: readFileSync(join(built, file)), contentType });
  });
  const kept = await keptBytes(page);
  const status = await page.evaluate(
    async ([kept, name]) => {
      const address = "/vectors/ritournelle_core.js";
      const rules = await import(/* @vite-ignore */ address);
      await rules.default();
      const everything = await (await fetch("/api/household")).arrayBuffer();
      const change = rules.add_a_member(new Uint8Array(kept), new Uint8Array(everything), name);
      const headers = { "content-type": "application/octet-stream" };
      const sent = { method: "POST", body: change, headers };
      return (await fetch("/api/household/changes", sent)).status;
    },
    [kept ?? [], name] as const,
  );
  expect(status).toBe(204);
}

export const to = (method: string, path: string) => (asked: Asked) =>
  asked.method === method && asked.path === path;
export const asksHousehold = to("GET", "/api/household");

/** Answers these requests in the place of the server, and lets the others through. */
export const instead =
  (which: (asked: Asked) => boolean, answer: Answer | null): Between =>
  async (asked, forward) =>
    which(asked) ? answer : forward();

/** These texts in every way in which something could have written them. */
export function secretsOf(texts: string[]): Buffer[] {
  const spelled = texts.flatMap((text) =>
    ["NFC", "NFD"].flatMap((form) => {
      const written = text.normalize(form);
      return [written, written.toLowerCase(), written.toUpperCase()];
    }),
  );
  return spelled
    .flatMap((text) => [
      Buffer.from(text, "utf8"),
      Buffer.from(text, "utf16le"),
      Buffer.from(text, "utf16le").swap16(),
      Buffer.from(encodeURIComponent(text)),
      Buffer.from(new URLSearchParams({ "": text }).toString().slice(1)),
      Buffer.from(JSON.stringify(text).slice(1, -1)),
    ])
    .flatMap(written);
}

/** The 16 bytes of a recovery code. */
export function readCode(code: string): Buffer {
  const bits = [...code]
    .map((letter) => "0123456789ABCDEFGHJKMNPQRSTVWXYZ".indexOf(letter))
    .map((value) => value.toString(2).padStart(5, "0"))
    .join("");
  return Buffer.from(
    Array.from({ length: 16 }, (_, at) => Number.parseInt(bits.slice(8 * at, 8 * at + 8), 2)),
  );
}

/** These bytes as they may stand in a request: as they are, in hexadecimal and in base64. */
export function written(bytes: Buffer): Buffer[] {
  // In base64, how bytes are written depends on their place among those before them. What the
  // neighbours decide is left out.
  const base64 = [0, 1, 2].map((before) => {
    const text = Buffer.concat([Buffer.alloc(before), bytes]).toString("base64");
    return text.replace(/=+$/, "").slice(before === 0 ? 0 : before + 1, -2);
  });
  const urls = base64.map((text) => text.replaceAll("+", "-").replaceAll("/", "_"));
  const hex = bytes.toString("hex");
  return [bytes, ...[hex, hex.toUpperCase(), ...base64, ...urls].map((text) => Buffer.from(text))];
}

/** A household that is ready to be set up. */
export async function prepared(context: BrowserContext, server: Server) {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  expect(await keeper.prepare({ ...lilas, code: await server.code() })).toHaveProperty(
    "recoveryCode",
  );
  return { page, keeper };
}

/** Every wait of the worker is a hundred times shorter, so that a test sees its end. */
export const impatient = `
  const whole = AbortSignal.timeout.bind(AbortSignal);
  AbortSignal.timeout = (milliseconds) => whole(milliseconds / 100);`;

/** Lets one request of a kind through to the server, but holds its answer until `release`. */
export function holdAnswer(server: Server, which: (asked: Asked) => boolean) {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  let reached = false;
  server.put(async (asked, forward) => {
    const answer = await forward();
    if (which(asked) && !reached) {
      reached = true;
      await held;
    }
    return answer;
  });
  return { release, isReached: () => expect.poll(() => reached).toBe(true) };
}

export const aMoment = () => new Promise((resolve) => setTimeout(resolve, 300));
export const count = (server: Server, call: string) =>
  server.calls().filter((one) => one === call).length;
