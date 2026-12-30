// The keeper, which holds every secret, in a real browser and against the real server. No screen
// uses it here: the tests call it through a page of their own.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { type BrowserContext, expect, type Page } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import {
  type Answer,
  type Asked,
  answerWith,
  type Between,
  failed,
  keeperOf,
  lilas,
  newStranger,
  openKeeper,
  type Server,
  test,
} from "./households.ts";

const { password, userName } = lilas;

/** What a screen shows of the household, without the identifiers, which are random. */
const seen = (opened: unknown) => {
  const { name, timeZone, firstDay, members, unread } = opened as Household;
  const people = members.map(({ name, manager }) => ({ name, manager }));
  return { name, timeZone, firstDay, members: people, unread };
};
const home = {
  name: "Rue des Lilas",
  timeZone: "Europe/Paris",
  firstDay: 1,
  members: [{ name: "Léa", manager: true }],
  unread: [],
};

/** What the browser keeps, as bytes. */
function keptBytes(page: Page): Promise<number[] | null> {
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
function changeKept(page: Page, bytes: number[] | null): Promise<void> {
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
async function addMember(page: Page, name: string): Promise<void> {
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

const to = (method: string, path: string) => (asked: Asked) =>
  asked.method === method && asked.path === path;
const asksHousehold = to("GET", "/api/household");

/** Answers these requests in the place of the server, and lets the others through. */
const instead =
  (which: (asked: Asked) => boolean, answer: Answer | null): Between =>
  async (asked, forward) =>
    which(asked) ? answer : forward();

test("a household is set up, and is there after the page was closed", async ({
  newServer,
  stranger,
}) => {
  const page = await openKeeper(stranger, newServer);
  const keeper = keeperOf(page);
  expect(await keeper.state()).toBe("new");
  expect(await keeper.seemsSignedIn()).toBe(false);
  expect(await keeper.setUp()).toEqual(failed("not_prepared"));
  expect(await keeper.checkCode("0000-0000-0000-0000")).toEqual(failed("wrong_code"));
  const code = await newServer.code();
  expect(await keeper.checkCode(code.toLowerCase())).toBeUndefined();

  const { recoveryCode } = (await keeper.prepare({ ...lilas, code })) as { recoveryCode: string };
  expect(recoveryCode).toMatch(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){6}$/);
  // Nothing exists before the person has written that down.
  expect(await keeper.state()).toBe("new");
  expect(seen(await keeper.setUp())).toEqual(home);

  await page.close();
  const next = keeperOf(await openKeeper(stranger, newServer));
  expect(await next.seemsSignedIn()).toBe(true);
  expect(await next.state()).toBe("signedIn");
  expect(seen(await next.open())).toEqual(home);
});

test("what cannot be used is refused before anything is sent", async ({ newServer, stranger }) => {
  const keeper = keeperOf(await openKeeper(stranger, newServer));
  const input = { ...lilas, code: "" };
  for (const [change, failure] of [
    [{ userName: "l éa" }, "bad_user_name"],
    [{ householdName: "" }, "bad_household_name"],
    [{ name: " " }, "bad_name"],
    [{ timeZone: "" }, "bad_settings"],
  ] as const) {
    expect(await keeper.prepare({ ...input, ...change })).toEqual(failed(failure));
  }
  expect(await keeper.signIn("l éa", password)).toEqual(failed("bad_user_name"));
  expect(newServer.calls()).toEqual([]);
});

test("the first screen does not wait for the encryption", async ({ page, server }) => {
  let asked = false;
  // Never answered.
  await page.route("**/*.wasm", () => {
    asked = true;
  });
  await page.goto(server.url);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  // It was asked for all the same, by a page that has shown itself.
  await expect.poll(() => asked).toBe(true);
});

test("the screen answers while a password is worked on", async ({ server, stranger }) => {
  const page = await openKeeper(stranger, server);
  // The other tests share the processors, which can hold up any page for a moment: the best of a
  // few tries counts. A page that does the work itself stands still each time.
  await expect(async () => {
    const { longest, turns } = await page.evaluate(
      async ([userName, password]) => {
        let [longest, turns, last, over] = [0, 0, performance.now(), false];
        const turn = () => {
          const now = performance.now();
          longest = Math.max(longest, now - last);
          last = now;
          turns += 1;
          if (!over) {
            setTimeout(turn);
          }
        };
        turn();
        await window.keeperForTests.signIn(userName, password);
        over = true;
        return { longest, turns };
      },
      [userName, password] as const,
    );
    // It did take a while, during which the page went on.
    expect(turns).toBeGreaterThan(20);
    expect(longest).toBeLessThan(100);
  }).toPass({ intervals: [0], timeout: 30_000 });
});

test("the password and the recovery code are in no request", async ({
  newServer,
  stranger,
  browser,
}) => {
  const page = await openKeeper(stranger, newServer);
  // What the worker tells the page.
  const keeper = keeperOf(page);
  const code = await newServer.code();
  await keeper.checkCode(code);
  const { recoveryCode } = (await keeper.prepare({ ...lilas, code })) as { recoveryCode: string };
  expect(seen(await keeper.setUp())).toEqual(home);
  await keeper.signIn(userName, "a wrong password, sent by mistake");
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  const kept = Buffer.from((await keptBytes(page)) ?? []);
  await keeper.signOut();
  const other = await newStranger(browser);
  await keeperOf(await openKeeper(other, newServer)).signIn("LÉA", password.normalize("NFD"));
  await other.close();

  // `Kept` ends with the member's secret, the founding (32 bytes each) and a place in the list.
  const secret = kept.subarray(kept.length - 100, kept.length - 68);
  const plain = recoveryCode.replaceAll("-", "");
  const texts = [password, "a wrong password, sent by mistake", recoveryCode, plain];
  const secrets = [
    secret,
    readCode(plain),
    ...texts.flatMap((text) =>
      ["NFC", "NFD"].flatMap((form) => {
        const written = text.normalize(form);
        return [written, written.toLowerCase(), written.toUpperCase()].flatMap((text) => [
          Buffer.from(text, "utf8"),
          Buffer.from(text, "utf16le"),
          Buffer.from(text, "utf16le").swap16(),
          Buffer.from(encodeURIComponent(text)),
          Buffer.from(new URLSearchParams({ "": text }).toString().slice(1)),
          Buffer.from(JSON.stringify(text).slice(1, -1)),
        ]);
      }),
    ),
  ];
  const needles = secrets.flatMap(written);
  const sent = newServer.asked.map(({ method, path, headers, body }) =>
    Buffer.concat([Buffer.from(`${method} ${path}\n${JSON.stringify(headers)}\n`), body]),
  );
  // Nothing would be proved if the requests were not there, or the search found nothing.
  expect(newServer.calls()).toContain("POST /api/setup");
  expect(sent.some((request) => request.includes(Buffer.from(userName)))).toBe(true);
  for (const needle of needles) {
    expect(needle.length).toBeGreaterThan(12);
    expect(sent.filter((request) => request.includes(needle))).toEqual([]);
  }
});

/** The 16 bytes of a recovery code. */
function readCode(code: string): Buffer {
  const bits = [...code]
    .map((letter) => "0123456789ABCDEFGHJKMNPQRSTVWXYZ".indexOf(letter))
    .map((value) => value.toString(2).padStart(5, "0"))
    .join("");
  return Buffer.from(
    Array.from({ length: 16 }, (_, at) => Number.parseInt(bits.slice(8 * at, 8 * at + 8), 2)),
  );
}

/** These bytes as they may stand in a request: as they are, in hexadecimal and in base64. */
function written(bytes: Buffer): Buffer[] {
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

test("the page gets no key and no password from the worker", async ({ newServer, stranger }) => {
  await stranger.addInitScript(() => {
    const told: string[] = [];
    Object.assign(window, { told });
    const { Worker } = window;
    window.Worker = class extends Worker {
      constructor(...input: ConstructorParameters<typeof Worker>) {
        super(...input);
        this.addEventListener("message", ({ data }) => {
          const plain = (_: string, value: unknown) => {
            const fits =
              value === null ||
              typeof value !== "object" ||
              Array.isArray(value) ||
              Object.getPrototypeOf(value) === Object.prototype;
            return fits ? value : "NOT PLAIN";
          };
          told.push(JSON.stringify(data, plain));
        });
      }
    };
  });
  const page = await openKeeper(stranger, newServer);
  const keeper = keeperOf(page);
  const { recoveryCode } = (await keeper.prepare({
    ...lilas,
    code: await newServer.code(),
  })) as { recoveryCode: string };
  const { me } = (await keeper.setUp()) as Household;
  await keeper.signIn(userName, password);
  await keeper.open();

  const told: string[] = await page.evaluate(() => (window as unknown as { told: string[] }).told);
  const household = { ...home, me, members: [{ id: me, ...home.members[0] }] };
  const results = told.map((one) => JSON.parse(one)).filter(({ kind }) => kind === "done");
  expect(results.map(({ result }) => result)).toEqual([
    { recoveryCode },
    household,
    household,
    household,
  ]);
});

test("accents typed in two ways open the same household", async ({ server, stranger }) => {
  const keeper = keeperOf(await openKeeper(stranger, server));
  expect(await keeper.state()).toBe("signedOut");
  for (const form of ["NFC", "NFD"]) {
    // A phone writes the first letter large.
    const [user, secret] = ["Léa", password].map((text) => text.normalize(form)) as [
      string,
      string,
    ];
    expect(seen(await keeper.signIn(user, secret)), form).toEqual(home);
  }
  // Nothing else of a password is changed.
  expect(await keeper.signIn(userName, `${password} `)).toEqual(failed("wrong"));
  expect(await keeper.signIn("lea", password)).toEqual(failed("wrong"));
});

test("signing out in one tab signs out the other", async ({ context, server }) => {
  const [first, second] = [await openKeeper(context, server), await openKeeper(context, server)];
  const [one, two] = [keeperOf(first), keeperOf(second)];
  expect(await one.state()).toBe("signedIn");
  expect(await two.state()).toBe("signedIn");
  const heard = second.evaluate(
    () => new Promise<void>((resolve) => window.keeperForTests.follow(resolve)),
  );

  expect(await one.signOut()).toBeUndefined();

  await heard;
  expect(await two.seemsSignedIn()).toBe(false);
  expect(await two.state()).toBe("signedOut");
  expect(await two.open()).toEqual(failed("signed_out"));
  expect(await keptBytes(second)).toBeNull();
  expect(await context.cookies()).toEqual([]);
  // The session is over for the server too.
  expect(server.calls()).toContain("DELETE /api/session");

  // And back again, in both.
  const back = second.evaluate(
    () => new Promise<void>((resolve) => window.keeperForTests.follow(resolve)),
  );
  expect(seen(await one.signIn(userName, password))).toEqual(home);
  await back;
  expect(seen(await two.open())).toEqual(home);
});

test("an unreachable server signs nobody out", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  const before = await keptBytes(page);
  const html = "text/html; charset=utf-8";
  const json = "application/json";
  const cases: [string, Answer | null][] = [
    ["no answer", null],
    ["the login page of a hotel", answerWith(200, html, "<!doctype html><p>Welcome</p>")],
    ["the login page of a proxy", answerWith(401, html, "<!doctype html><p>Log in</p>")],
    ["a proxy with an answer like ours", answerWith(401, json, '{"error":"unauthorized"}')],
    ["a proxy that sends elsewhere", { ...answerWith(302, html, ""), headers: { location: "/" } }],
    ["a database that fails", answerWith(503, json, '{"error":"unavailable"}')],
    ["a proxy without a server", answerWith(502, html, "Bad gateway")],
  ];
  for (const [what, answer] of cases) {
    server.put(instead(({ path }) => path.startsWith("/api/"), answer));
    const why = what === "a proxy with an answer like ours" ? "failed" : "unreachable";
    expect(await keeper.open(), what).toEqual(failed(why));
    expect(await keeper.state(), what).toBe("signedIn");
    expect(await keeper.seemsSignedIn(), what).toBe(true);
  }
  await server.stop();
  server.put((_, forward) => forward());
  expect(await keeper.open()).toEqual(failed("unreachable"));
  expect(await keptBytes(page)).toEqual(before);

  await server.restart();
  expect(seen(await keeper.open())).toEqual(home);
});

test("a session that is over for the server is over here", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  await context.clearCookies();
  expect(await keeper.state()).toBe("signedIn");
  expect(await keeper.open()).toEqual(failed("signed_out"));
  expect(await keptBytes(page)).toBeNull();
  expect(await keeper.seemsSignedIn()).toBe(false);
  expect(await keeper.state()).toBe("signedOut");
});

test("a list from before the last known change is refused", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  let older: Answer | undefined;
  server.put(async (asked, forward) => {
    const answer = await forward();
    if (asksHousehold(asked)) {
      older ??= answer;
    }
    return answer;
  });
  await keeper.open();
  await addMember(page, "Hugo");
  const names = ((await keeper.open()) as Household).members.map(({ name }) => name);
  expect(names).toEqual(["Léa", "Hugo"]);
  const known = await keptBytes(page);

  server.put(instead(asksHousehold, older ?? null));
  expect(await keeper.open()).toEqual(failed("out_of_step"));
  // Nothing is forgotten, so the right list opens again.
  expect(await keptBytes(page)).toEqual(known);
  expect(await keeper.state()).toBe("signedIn");
  server.put((_, forward) => forward());
  expect(await keeper.open()).toHaveProperty("name", home.name);

  // A device that knows another founding: 68 bytes from the end begins its fingerprint.
  const elsewhere = [...(known ?? [])];
  const place = elsewhere.length - 68;
  elsewhere[place] = (elsewhere[place] ?? 0) ^ 1;
  await changeKept(page, elsewhere);
  expect(await keeper.open()).toEqual(failed("other_household"));
  expect(await keptBytes(page)).toEqual(elsewhere);
  // What the device kept can be spoilt. Whatever it is, the password opens the door again.
  await changeKept(page, [1, 2, 3]);
  expect(await keeper.open()).toEqual(failed("damaged"));
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
});

test("what cannot be read is told with whose it is", async ({ context, server }) => {
  const keeper = keeperOf(await openKeeper(context, server));
  server.put(async (asked, forward) => {
    const answer = await forward();
    if (asksHousehold(asked)) {
      // The two records are the last things in it: the end of the member's is spoilt.
      const at = answer.body.length - 1;
      answer.body[at] = (answer.body[at] ?? 0) ^ 1;
    }
    return answer;
  });
  const opened = (await keeper.open()) as Household;
  expect(opened.name).toBe(home.name);
  expect(opened.members).toEqual([{ id: opened.me, name: null, manager: true }]);
  expect(opened.unread).toEqual([{ of: opened.me, why: "swapped", by: null }]);
});

test("a password locks the keys again once the list has gone on", async ({
  context,
  server,
  stranger,
}) => {
  const page = await openKeeper(context, server);
  let before: Answer | undefined;
  server.put(async (asked, forward) => {
    const answer = await forward();
    before ??= asksHousehold(asked) ? answer : undefined;
    return answer;
  });
  await keeperOf(page).open();
  await addMember(page, "Hugo");

  const locks = () => server.calls().filter((call) => call.startsWith("PUT "));
  const keeper = keeperOf(await openKeeper(stranger, server));
  // Even if the server does not take the new lock, they are signed in.
  const broken = answerWith(503, "application/json", '{"error":"unavailable"}');
  server.put(instead(to("PUT", "/api/account/password-lock"), broken));
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  expect(locks()).toHaveLength(1);
  server.put((_, forward) => forward());
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  expect(locks()).toHaveLength(2);
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  expect(locks()).toHaveLength(2);

  // From now on a new device is not shown the list from before either.
  server.put(instead(asksHousehold, before ?? null));
  expect(await keeper.signIn(userName, password)).toEqual(failed("out_of_step"));
  expect(await keeper.state()).toBe("signedOut");
  // No session is left behind without keys.
  expect(await stranger.cookies()).toEqual([]);
});

test("a lock that does not open is no wrong password", async ({ server, stranger }) => {
  const page = await openKeeper(stranger, server);
  const keeper = keeperOf(page);
  server.put(async (asked, forward) => {
    const answer = await forward();
    if (to("POST", "/api/session")(asked)) {
      const at = answer.body.length - 1;
      answer.body[at] = (answer.body[at] ?? 0) ^ 1;
    }
    return answer;
  });
  expect(await keeper.signIn(userName, password)).toEqual(failed("lock"));
  expect(await keptBytes(page).catch(() => null)).toBeNull();
  expect(await stranger.cookies()).toEqual([]);
});

/** A household that is ready to be set up. */
async function prepared(context: BrowserContext, server: Server) {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  expect(await keeper.prepare({ ...lilas, code: await server.code() })).toHaveProperty(
    "recoveryCode",
  );
  return { page, keeper };
}

test("a set-up whose answer was lost is sent again as it was", async ({ newServer, stranger }) => {
  const { keeper } = await prepared(stranger, newServer);
  const setsUp = to("POST", "/api/setup");
  newServer.put(async (asked, forward) => {
    await forward();
    return setsUp(asked) ? null : forward();
  });
  expect(await keeper.setUp()).toEqual(failed("unreachable"));
  newServer.put((_, forward) => forward());
  expect(seen(await keeper.setUp())).toEqual(home);
  // A browser may also send a request again by itself, if the connection broke.
  const [first, ...more] = newServer.asked.filter(setsUp).map(({ body }) => body.toString("hex"));
  expect(more.length).toBeGreaterThan(0);
  expect(new Set(more)).toEqual(new Set([first]));
});

test("a set-up whose answer was lost gets in after the server started again", async ({
  newServer,
  stranger,
}) => {
  const { keeper } = await prepared(stranger, newServer);
  newServer.put(async (_, forward) => {
    await forward();
    return null;
  });
  expect(await keeper.setUp()).toEqual(failed("unreachable"));
  await newServer.restart();
  newServer.put((_, forward) => forward());
  expect(seen(await keeper.setUp())).toEqual(home);
  expect(await keeper.state()).toBe("signedIn");
});

test("of two people who set up a server at once, one hears that it is done", async ({
  newServer,
  stranger,
  browser,
}) => {
  const other = await newStranger(browser);
  const [{ keeper: one }, { keeper: two }] = [
    await prepared(stranger, newServer),
    await prepared(other, newServer),
  ];
  expect(seen(await one.setUp())).toEqual(home);
  expect(await two.setUp()).toEqual(failed("already_set_up"));
  expect(await two.state()).toBe("signedOut");
  await other.close();
});

test("a new setup code serves for what was prepared with the old one", async ({
  newServer,
  stranger,
}) => {
  const { keeper } = await prepared(stranger, newServer);
  await newServer.restart();
  expect(await keeper.setUp()).toEqual(failed("wrong_code"));
  await keeper.checkCode(await newServer.code());
  expect(seen(await keeper.setUp())).toEqual(home);
});

test("signing in ends the session that the browser had", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  const cookie = async () => (await context.cookies())[0]?.value;
  const earlier = await cookie();
  expect(earlier).toBeDefined();
  // The keys are gone, but not the session.
  await changeKept(page, null);
  expect(await keeper.state()).toBe("signedOut");
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);

  expect(await cookie()).not.toBe(earlier);
  const headers = { cookie: `__Host-ritournelle=${earlier}` };
  const { status } = await fetch(`${server.url}/api/household`, { headers });
  expect(status).toBe(401);

  // Whoever tries to sign in here has left what was here before, also if they fail.
  expect(await keeper.signIn(userName, "a wrong password")).toEqual(failed("wrong"));
  expect(await keptBytes(page)).toBeNull();
  expect(await cookie()).toBeUndefined();
  expect(await keeper.state()).toBe("signedOut");
});

test("one tab waits for the other, so that nothing newer is written over", async ({
  context,
  server,
}) => {
  const [one, two] = [
    keeperOf(await openKeeper(context, server)),
    keeperOf(await openKeeper(context, server)),
  ];
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  let waiting = 0;
  server.put(async (asked, forward) => {
    if (asksHousehold(asked)) {
      waiting += 1;
      await held;
    }
    return forward();
  });
  const first = one.open();
  await expect.poll(() => waiting).toBe(1);
  const second = two.open();
  // The other tab has had time to ask, and what is on the device still says who is here.
  expect(await two.seemsSignedIn()).toBe(true);
  await new Promise((resolve) => setTimeout(resolve, 200));
  expect(waiting).toBe(1);
  release();
  expect(seen(await first)).toEqual(home);
  expect(seen(await second)).toEqual(home);
  expect(waiting).toBe(2);
});

test("signing out without the server takes the keys away all the same", async ({
  context,
  server,
}) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  server.put(async () => null);
  expect(await keeper.signOut()).toEqual(failed("session_left"));
  expect(await keptBytes(page)).toBeNull();
  expect(await keeper.seemsSignedIn()).toBe(false);
  expect(await keeper.state()).toEqual(failed("unreachable"));
  server.put((_, forward) => forward());
  expect(await keeper.state()).toBe("signedOut");
});

test("what the device keeps decides, whatever the mark says", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  await page.evaluate(() => localStorage.clear());
  expect(await keeper.seemsSignedIn()).toBe(false);
  expect(await keeper.state()).toBe("signedIn");
  expect(await keeper.seemsSignedIn()).toBe(true);

  await changeKept(page, null);
  expect(await keeper.seemsSignedIn()).toBe(true);
  expect(await keeper.state()).toBe("signedOut");
  expect(await keeper.seemsSignedIn()).toBe(false);
});

test("a browser without storage signs in for the visit", async ({ server, stranger }) => {
  server.beforeWorker("Object.defineProperty(self, 'indexedDB', { value: undefined });");
  const page = await openKeeper(stranger, server);
  const keeper = keeperOf(page);
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);
  expect(await keeper.state()).toBe("signedIn");
  expect(seen(await keeper.open())).toEqual(home);
  // The other tab does not take the session away by looking.
  const other = keeperOf(await openKeeper(stranger, server));
  expect(await other.state()).toBe("signedOut");
  expect(seen(await keeper.open())).toEqual(home);
  // Both can be signed in, and signing out in one ends it in the other.
  expect(seen(await other.signIn(userName, password))).toEqual(home);
  expect(seen(await keeper.open())).toEqual(home);
  expect(await other.signOut()).toBeUndefined();
  await expect.poll(() => keeper.state()).toBe("signedOut");

  expect(seen(await keeper.signIn(userName, password))).toEqual(home);
  await page.reload();
  await page.waitForFunction(() => window.keeperForTests !== undefined);
  expect(await keeper.state()).toBe("signedOut");
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);
  expect(await keeper.signOut()).toBeUndefined();
  expect(await keeper.state()).toBe("signedOut");
});

test("a browser that refuses the cookie is told so", async ({ server, stranger, newServer }) => {
  const withoutCookies: Between = async (_, forward) => {
    const { headers, ...rest } = await forward();
    const { "set-cookie": __, ...others } = headers;
    return { headers: others, ...rest };
  };
  server.put(withoutCookies);
  const page = await openKeeper(stranger, server);
  const keeper = keeperOf(page);
  expect(await keeper.signIn(userName, password)).toEqual(failed("cookie_refused"));
  expect(await keeper.state()).toBe("signedOut");

  newServer.put(withoutCookies);
  const { keeper: founder } = await prepared(stranger, newServer);
  expect(await founder.setUp()).toEqual(failed("cookie_refused"));
  // The household is there, and the keys are not on this device.
  expect(await founder.state()).toBe("signedOut");
  newServer.put((_, forward) => forward());
  expect(seen(await founder.setUp())).toEqual(home);
});

test("nobody signs in on a page that came without HTTPS", async ({ server, stranger }) => {
  // A name that is not of this machine, so that the browser does not trust the way to it.
  await stranger.route("http://home.example/**", async (route) => {
    const url = route.request().url().replace("http://home.example", server.url);
    const { status, headers, body } = await stranger.request
      .fetch(url, { method: route.request().method() })
      .then(async (answer) => ({
        status: answer.status(),
        headers: answer.headers(),
        body: await answer.body(),
      }));
    await route.fulfill({ status, headers, body });
  });
  const keeper = keeperOf(await openKeeper(stranger, { ...server, url: "http://home.example" }));
  expect(await keeper.state()).toBe("signedOut");
  expect(await keeper.signIn(userName, password)).toEqual(failed("insecure"));
  expect(await keeper.checkCode("")).toEqual(failed("insecure"));
  expect(await keeper.prepare({ ...lilas, code: "" })).toEqual(failed("insecure"));
  expect(server.calls().filter((call) => call.startsWith("POST"))).toEqual([]);
});

const workerOf = (page: Page) => {
  const [worker] = page.workers();
  if (worker === undefined) {
    throw new Error("The page has no worker.");
  }
  return worker;
};

for (const [how, stop] of [
  ["the browser ends it", () => self.close()],
  [
    "an error nobody foresaw",
    () => {
      setTimeout(() => {
        throw new Error("a crash for the test");
      });
    },
  ],
] as const) {
  test(`nobody waits for a worker that stopped: ${how}`, async ({ context, server }) => {
    const page = await openKeeper(context, server);
    const keeper = keeperOf(page);
    await keeper.state();
    let asked = false;
    server.put(async () => {
      asked = true;
      return new Promise(() => {});
    });
    const waits = keeper.open();
    await expect.poll(() => asked).toBe(true);
    await workerOf(page).evaluate(stop);
    expect(await waits).toEqual(failed("failed"));
    // The next step has another worker, and the lock of the one that is gone is free.
    server.put((_, forward) => forward());
    expect(seen(await keeper.open())).toEqual(home);
  });
}

test("a crash of the shared rules is told, and another worker goes on", async ({
  server,
  stranger,
}) => {
  // The first worker of this browser runs into it, the others do not.
  server.beforeWorker(`
    const load = WebAssembly.instantiateStreaming;
    WebAssembly.instantiateStreaming = async (...input) => {
      const { instance, module } = await load(...input);
      const attempt_new = () => { throw new WebAssembly.RuntimeError("unreachable"); };
      return { module, instance: { exports: { ...instance.exports, attempt_new } } };
    };`);
  const page = await openKeeper(stranger, server);
  const said: string[] = [];
  page.on("console", (message) => said.push(message.text()));
  const keeper = keeperOf(page);
  expect(await keeper.signIn(userName, password)).toEqual(failed("failed"));
  expect(said).toEqual(["The keeper stopped: RuntimeError."]);
  server.beforeWorker("");
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);
});

test("a device with too little memory for a password says so", async ({ server, stranger }) => {
  server.changeRules((rules) => withMemoryOf(rules, 8 * 16));
  const keeper = keeperOf(await openKeeper(stranger, server));
  expect(await keeper.signIn(userName, password)).toEqual(failed("too_little_memory"));
  // It goes on with everything else.
  expect(await keeper.signIn("l éa", password)).toEqual(failed("bad_user_name"));
});

/** The same program with no more than so many pages of 64 KiB. */
function withMemoryOf(rules: Buffer, most: number): Buffer {
  // Each section has a number, a length and its content. The length is written 7 bits at a time.
  const read = (at: number): [value: number, next: number] => {
    let [value, shift, next] = [0, 0, at];
    for (;;) {
      const byte = rules[next++] ?? 0;
      value += (byte & 0x7f) << shift;
      shift += 7;
      if (byte < 0x80) {
        return [value, next];
      }
    }
  };
  const write = (value: number): number[] =>
    value < 0x80 ? [value] : [(value & 0x7f) | 0x80, ...write(value >> 7)];
  for (let at = 8; at < rules.length; ) {
    const [length, content] = read(at + 1);
    if (rules[at] === 5) {
      // One memory, of which only the least is said.
      expect([...rules.subarray(content, content + 2)]).toEqual([1, 0]);
      const [least] = read(content + 2);
      const next = [1, 1, ...write(least), ...write(most)];
      return Buffer.concat([
        rules.subarray(0, at),
        Buffer.from([5, ...write(next.length), ...next]),
        rules.subarray(content + length),
      ]);
    }
    at = content + length;
  }
  throw new Error("The shared rules have no memory.");
}

test("a keeper whose files are not there says so, and tries again", async ({
  server,
  stranger,
}) => {
  const page = await stranger.newPage();
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto(`${server.url}/keeper-page/`);
  const keeper = keeperOf(page);
  expect(await keeper.signIn(userName, password)).toEqual(failed("not_loaded"));
  // Who is here can be told without them.
  expect(await keeper.state()).toBe("signedOut");
  await page.unroute("**/*.wasm");
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);

  await page.route("**/worker-*.js", (route) => route.abort());
  await page.reload();
  expect(await keeper.state()).toEqual(failed("not_loaded"));
  await page.unroute("**/worker-*.js");
  expect(await keeper.state()).toBe("signedIn");
});
