// The keeper, which holds every secret, in a real browser and against the real server: signing in,
// what leaves it, and what it makes of the answers. No screen uses it here: the tests call it through
// a page of their own. Setting up is in `keeper-setup.spec.ts`; several tabs, the storage and a
// worker that stops are in `keeper-tabs.spec.ts`.
import { expect } from "@playwright/test";
import type { Household } from "../src/keeper/messages.ts";
import {
  type Answer,
  answerWith,
  type Between,
  failed,
  keeperOf,
  lilas,
  newStranger,
  openKeeper,
  test,
} from "./households.ts";
import {
  addMember,
  aMoment,
  asksHousehold,
  changeKept,
  count,
  home,
  instead,
  keptBytes,
  prepared,
  readCode,
  secretsOf,
  seen,
  to,
  written,
} from "./keeper-tools.ts";

const { password, userName } = lilas;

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
  const needles = [...[secret, readCode(plain)].flatMap(written), ...secretsOf(texts)];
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
  expect(await keeper.open()).toMatchObject({ failure: "out_of_step", question: { missing: 1 } });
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
  browser,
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
  // It is sent once they are in, and the next step waits for it.
  await expect.poll(locks).toHaveLength(1);
  server.put((_, forward) => forward());
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  await expect.poll(locks).toHaveLength(2);
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  expect(await keeper.open()).toHaveProperty("name", home.name);
  expect(locks()).toHaveLength(2);

  // From now on a new device is not shown the list from before either.
  server.put(instead(asksHousehold, before ?? null));
  const later = await newStranger(browser);
  const next = keeperOf(await openKeeper(later, server));
  // No backup explains a list that lacks what the keys came with, so nobody is asked.
  expect(await next.signIn(userName, password)).toEqual(failed("damaged"));
  expect(await next.state()).toBe("signedOut");
  // No session is left behind without keys.
  expect(await later.cookies()).toEqual([]);
  await later.close();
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

test("what a device knew of the list outlives a sign-out", async ({ context, server }) => {
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  let older: Answer | undefined;
  server.put(async (asked, forward) => {
    const answer = await forward();
    older ??= asksHousehold(asked) ? answer : undefined;
    return answer;
  });
  await keeper.open();
  await addMember(page, "Hugo");
  await keeper.open();
  expect(await keeper.signOut()).toBeUndefined();

  // The locked keys do not know of Hugo, but this device does.
  server.put(instead(asksHousehold, older ?? null));
  let accept: number[] = [];
  for (let times = 0; times < 2; times += 1) {
    const refused = await keeper.signIn(userName, password);
    expect(refused).toMatchObject({ failure: "out_of_step", question: { missing: 1 } });
    accept = (refused as { question: { accept: number[] } }).question.accept;
    expect(await keptBytes(page)).toBeNull();
    expect(await context.cookies()).toEqual([]);
  }
  // Someone knows that a backup was restored, and from now on this is what the device knows.
  const accepted = await keeper.signIn(userName, password, accept);
  expect(seen(accepted)).toEqual(home);
  expect(seen(await keeper.open())).toEqual(home);
  await keeper.signOut();
  expect(seen(await keeper.signIn(userName, password))).toEqual(home);
});

test("locking the keys again holds up nobody", async ({ context, server, stranger }) => {
  await addMember(await openKeeper(context, server), "Hugo");
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.put(async (asked, forward) => {
    if (asked.method === "PUT") {
      await held;
    }
    return forward();
  });
  const keeper = keeperOf(await openKeeper(stranger, server));
  expect(await keeper.signIn(userName, password)).toHaveProperty("name", home.name);
  await expect.poll(() => count(server, "PUT /api/account/password-lock")).toBe(1);
  // Its answer could bring back a cookie, so whatever comes next waits for it.
  const opening = keeper.open();
  await aMoment();
  expect(count(server, "GET /api/household")).toBe(2);
  release();
  expect(await opening).toHaveProperty("name", home.name);
});

test("no session is left behind if the household cannot be had", async ({ server, stranger }) => {
  const page = await openKeeper(stranger, server);
  const broken = answerWith(503, "application/json", '{"error":"unavailable"}');
  server.put(instead(asksHousehold, broken));
  expect(await keeperOf(page).signIn(userName, password)).toEqual(failed("unreachable"));
  expect(await stranger.cookies()).toEqual([]);
  expect(await keptBytes(page)).toBeNull();
});

test("the browser keeps neither the password nor the recovery code", async ({
  newServer,
  stranger,
}) => {
  const page = await openKeeper(stranger, newServer);
  const keeper = keeperOf(page);
  const { recoveryCode } = (await keeper.prepare({
    ...lilas,
    code: await newServer.code(),
  })) as { recoveryCode: string };
  expect(seen(await keeper.setUp())).toEqual(home);
  await keeper.signIn(userName, password);

  const kept = Buffer.from(
    await page.evaluate(async () => {
      const parts: Uint8Array[] = [];
      const text = new TextEncoder();
      const add = (value: unknown) => {
        if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) {
          parts.push(new Uint8Array(value instanceof ArrayBuffer ? value : value.buffer));
        } else {
          parts.push(text.encode(JSON.stringify(value) ?? ""));
        }
      };
      add(document.cookie);
      add({ ...localStorage });
      add({ ...sessionStorage });
      const request = <T>(asked: IDBRequest<T>) =>
        new Promise<T>((resolve, reject) => {
          asked.onsuccess = () => resolve(asked.result);
          asked.onerror = () => reject(asked.error);
        });
      for (const { name } of await indexedDB.databases()) {
        const database = await request(indexedDB.open(name ?? ""));
        for (const store of database.objectStoreNames) {
          const objects = database.transaction(store).objectStore(store);
          const [keys, values] = [objects.getAllKeys(), objects.getAll()];
          for (const value of [await request(keys), await request(values)].flat()) {
            add(value);
          }
        }
        database.close();
      }
      for (const name of await caches.keys()) {
        const cache = await caches.open(name);
        for (const one of await cache.keys()) {
          add(one.url);
          add(await (await cache.match(one))?.arrayBuffer());
        }
      }
      const all = new Uint8Array(parts.reduce((length, part) => length + part.length, 0));
      let at = 0;
      for (const part of parts) {
        all.set(part, at);
        at += part.length;
      }
      return [...all];
    }),
  );
  // The search does find what is there: the mark, and the keys.
  expect(kept.includes(Buffer.from("ritournelle.signedIn"))).toBe(true);
  expect(kept.includes(Buffer.from((await keptBytes(page)) ?? []))).toBe(true);
  for (const needle of secretsOf([password, recoveryCode, recoveryCode.replaceAll("-", "")])) {
    expect(kept.includes(needle)).toBe(false);
  }
  expect(kept.includes(readCode(recoveryCode.replaceAll("-", "")))).toBe(false);
});
