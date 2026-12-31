// The keeper beside others: several tabs, a storage that refuses, a worker that stops, and an end to
// every wait.
import { expect, type Page } from "@playwright/test";
import { failed, keeperOf, lilas, openKeeper, test } from "./households.ts";
import {
  aMoment,
  asksHousehold,
  changeKept,
  count,
  holdAnswer,
  home,
  impatient,
  keptBytes,
  prepared,
  seen,
  to,
} from "./keeper-tools.ts";

const { password, userName } = lilas;

test("signing out in one tab signs out the other", async ({ context, server }) => {
  const [first, second] = [await openKeeper(context, server), await openKeeper(context, server)];
  const [one, two] = [keeperOf(first), keeperOf(second)];
  expect(await one.state()).toBe("signedIn");
  expect(await two.state()).toBe("signedIn");
  const heard = second.evaluate(
    () => new Promise<void>((resolve) => window.keeperForTests.follow(() => resolve())),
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
    () => new Promise<void>((resolve) => window.keeperForTests.follow(() => resolve())),
  );
  expect(seen(await one.signIn(userName, password))).toEqual(home);
  await back;
  expect(seen(await two.open())).toEqual(home);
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

test("nobody is said to be signed out while the browser keeps their keys", async ({
  context,
  server,
}) => {
  server.beforeWorker(
    "IDBObjectStore.prototype.delete = () => { throw new DOMException('Refused.'); };",
  );
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  expect(await keeper.signOut()).toEqual(failed("not_deleted"));
  // Their session is over all the same.
  expect(await context.cookies()).toEqual([]);
  expect(await keptBytes(page)).not.toBeNull();
  expect(await keeper.state()).toBe("signedIn");
  expect(await keeper.seemsSignedIn()).toBe(true);
  expect(await keeper.open()).toEqual(failed("not_deleted"));
  // And nobody else signs in over them.
  expect(await keeper.signIn(userName, password)).toEqual(failed("not_deleted"));
  expect(count(server, "POST /api/session")).toBe(0);
});

test("a storage that cannot be read is not an empty one", async ({ context, server }) => {
  server.beforeWorker(
    "IDBObjectStore.prototype.get = () => { throw new DOMException('Refused.'); };",
  );
  const keeper = keeperOf(await openKeeper(context, server));
  expect(await keeper.open()).toEqual(failed("failed"));
  // Someone may be signed in here, so signing out is what helps.
  expect(await keeper.state()).toBe("signedIn");
});

test("nobody waits for ever for the shared rules", async ({ context, server }) => {
  server.beforeWorker(impatient);
  const page = await context.newPage();
  // Never answered.
  await page.route("**/*.wasm", () => {});
  await page.goto(`${server.url}/keeper-page/`);
  const keeper = keeperOf(page);
  expect(await keeper.open()).toEqual(failed("not_loaded"));
  await page.unroute("**/*.wasm");
  expect(seen(await keeper.open())).toEqual(home);
});

test("who is here, and signing out, do not wait for the shared rules", async ({
  context,
  server,
}) => {
  const page = await context.newPage();
  await page.route("**/*.wasm", () => {});
  await page.goto(`${server.url}/keeper-page/`);
  const keeper = keeperOf(page);
  // This one waits.
  const opening = keeper.open();
  expect(await keeper.state()).toBe("signedIn");
  expect(await keeper.signOut()).toBeUndefined();
  expect(await keeper.state()).toBe("signedOut");
  await page.close();
  await opening.catch(() => {});
});

test("nobody waits for ever for a worker that does not come", async ({ context, server }) => {
  const page = await context.newPage();
  await page.clock.install();
  await page.route("**/worker-*.js", () => {});
  await page.goto(`${server.url}/keeper-page/`);
  const waits = keeperOf(page).state();
  await aMoment();
  await page.clock.fastForward(31_000);
  expect(await waits).toEqual(failed("not_loaded"));
});

test("a tab that does not answer holds nobody up for ever", async ({ context, server }) => {
  const silent = await openKeeper(context, server);
  // As one that the system put to sleep in the middle of something.
  await silent.evaluate(() => {
    navigator.locks.request("ritournelle", () => new Promise(() => {}));
  });
  server.beforeWorker(impatient);
  const page = await openKeeper(context, server);
  const keeper = keeperOf(page);
  expect(await keeper.state()).toBe("signedIn");
  expect(await keeper.open()).toEqual(failed("other_tab"));
  expect(await keeper.signIn(userName, password)).toEqual(failed("other_tab"));
  // The keys go all the same. Only the server does not hear of it.
  expect(await keeper.signOut()).toEqual(failed("session_left"));
  expect(await keptBytes(page)).toBeNull();
  expect(await keeper.state()).toEqual(failed("other_tab"));
  await silent.close();
  expect(await keeper.state()).toBe("signedOut");
});

test("a tab that wakes up after a sign-out does not bring the keys back", async ({
  context,
  server,
}) => {
  const [first, second] = [await openKeeper(context, server), await openKeeper(context, server)];
  const answer = holdAnswer(server, asksHousehold);
  const opening = keeperOf(first).open();
  await answer.isReached();
  // It waits a few seconds for the other tab, and no longer. The server hears of it in its turn.
  const leaving = keeperOf(second).signOut();
  await expect.poll(() => keptBytes(second)).toBeNull();
  expect(count(server, "DELETE /api/session")).toBe(0);
  answer.release();
  expect(await opening).toEqual(failed("signed_out"));
  expect(await leaving).toBeUndefined();
  expect(await context.cookies()).toEqual([]);
  expect(await keptBytes(second)).toBeNull();
  expect(await keeperOf(first).state()).toBe("signedOut");
  expect(await keeperOf(first).seemsSignedIn()).toBe(false);
});

test("a sign-out ends what another tab has begun, also a sign-in or a set-up", async ({
  server,
  newServer,
  stranger,
}) => {
  const [first, second] = [await openKeeper(stranger, server), await openKeeper(stranger, server)];
  let answer = holdAnswer(server, asksHousehold);
  const entering = keeperOf(first).signIn(userName, password);
  await answer.isReached();
  // The keys of this sign-in are not there yet, so only a wait shows that the other tab is done.
  let leaving = keeperOf(second).signOut();
  await new Promise((resolve) => setTimeout(resolve, 3500));
  answer.release();
  // The session was not refused by the browser: someone ended it.
  expect(await entering).toEqual(failed("signed_out"));
  expect(await leaving).toBeUndefined();
  expect(await keptBytes(second)).toBeNull();
  expect(await stranger.cookies()).toEqual([]);

  const { page, keeper } = await prepared(stranger, newServer);
  const other = await openKeeper(stranger, newServer);
  answer = holdAnswer(newServer, to("POST", "/api/setup"));
  const founding = keeper.setUp();
  await answer.isReached();
  leaving = keeperOf(other).signOut();
  await new Promise((resolve) => setTimeout(resolve, 3500));
  answer.release();
  expect(await founding).toEqual(failed("signed_out"));
  expect(await leaving).toBeUndefined();
  expect(await keptBytes(page)).toBeNull();
  expect(await stranger.cookies()).toEqual([]);
  // The household is there, and sent again it lets its founder in.
  expect(seen(await keeper.setUp())).toEqual(home);
});

test("signing out waits for what another tab has begun", async ({ context, server }) => {
  const [first, second] = [await openKeeper(context, server), await openKeeper(context, server)];
  const answer = holdAnswer(server, asksHousehold);
  const opening = keeperOf(first).open();
  await answer.isReached();
  const leaving = keeperOf(second).signOut();
  await aMoment();
  expect(count(server, "DELETE /api/session")).toBe(0);
  answer.release();
  expect(seen(await opening)).toEqual(home);
  expect(await leaving).toBeUndefined();
  expect(await keptBytes(second)).toBeNull();
});

test("signing in waits for what another tab has begun", async ({ context, server }) => {
  const [first, second] = [await openKeeper(context, server), await openKeeper(context, server)];
  const earlier = (await context.cookies())[0]?.value;
  const answer = holdAnswer(server, asksHousehold);
  const opening = keeperOf(first).open();
  await answer.isReached();
  const entering = keeperOf(second).signIn(userName, password);
  // Longer than the work of the password takes.
  await expect.poll(() => count(server, "POST /api/session/work")).toBe(1);
  await new Promise((resolve) => setTimeout(resolve, 2000));
  expect(count(server, "DELETE /api/session")).toBe(0);
  answer.release();
  expect(seen(await opening)).toEqual(home);
  expect(seen(await entering)).toEqual(home);
  expect((await context.cookies())[0]?.value).not.toBe(earlier);
  expect(seen(await keeperOf(first).open())).toEqual(home);
});

test("who asks while another tab signs in hears how that ended", async ({ server, stranger }) => {
  const [first, second] = [await openKeeper(stranger, server), await openKeeper(stranger, server)];
  const answer = holdAnswer(server, asksHousehold);
  const entering = keeperOf(first).signIn(userName, password);
  await answer.isReached();
  const state = keeperOf(second).state();
  await aMoment();
  answer.release();
  expect(seen(await entering)).toEqual(home);
  expect(await state).toBe("signedIn");
});
