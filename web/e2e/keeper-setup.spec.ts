// Setting up a new server through the keeper, also when an answer is lost on the way.
import { type BrowserContext, expect } from "@playwright/test";
import {
  answerWith,
  failed,
  keeperOf,
  lilas,
  newStranger,
  openKeeper,
  test,
} from "./households.ts";
import {
  aMoment,
  asksHousehold,
  changeKept,
  count,
  holdAnswer,
  home,
  instead,
  keptBytes,
  prepared,
  seen,
  to,
} from "./keeper-tools.ts";

const { password } = lilas;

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

test("what was sent to set up the server is not replaced before its fate is known", async ({
  newServer,
  stranger,
}) => {
  const { page, keeper } = await prepared(stranger, newServer);
  const input = { ...lilas, code: await newServer.code() };
  // As long as nothing was sent, someone can go back and change something.
  expect(await keeper.prepare(input)).toHaveProperty("recoveryCode");
  // A refusal says that the server did not take it.
  const wrong = answerWith(403, "application/json", '{"error":"wrong_code"}');
  newServer.put(instead(to("POST", "/api/setup"), wrong));
  expect(await keeper.setUp()).toEqual(failed("wrong_code"));
  expect(await keeper.prepare(input)).toHaveProperty("recoveryCode");

  newServer.put(async (_, forward) => {
    await forward();
    return null;
  });
  expect(await keeper.setUp()).toEqual(failed("unreachable"));
  expect(await keeper.prepare(input)).toEqual(failed("set_up_unknown"));
  // Most refusals say nothing of what was sent before.
  for (const [status, word, expected] of [
    [429, "wait", { failure: "wait", seconds: 30 }],
    [400, "bad_request", failed("failed")],
    [403, "wrong_origin", failed("wrong_origin")],
  ] as const) {
    const answer = answerWith(status, "application/json", JSON.stringify({ error: word }));
    newServer.put(instead(to("POST", "/api/setup"), answer));
    expect(await keeper.setUp()).toEqual(expected);
    expect(await keeper.prepare(input)).toEqual(failed("set_up_unknown"));
  }

  newServer.put((_, forward) => forward());
  expect(seen(await keeper.setUp())).toEqual(home);
  expect(await keptBytes(page)).not.toBeNull();
});

test("the second answer about a set-up that was sent before is told as it is", async ({
  newServer,
  stranger,
}) => {
  const { keeper } = await prepared(stranger, newServer);
  const json = "application/json";
  const taken = answerWith(409, json, '{"error":"already_set_up"}');
  for (const [second, expected] of [
    [answerWith(503, json, '{"error":"unavailable"}'), failed("unreachable")],
    [answerWith(429, json, '{"error":"wait"}'), { failure: "wait", seconds: 30 }],
  ] as const) {
    newServer.put(async (asked, forward) => {
      if (to("POST", "/api/setup")(asked)) {
        return taken;
      }
      return to("POST", "/api/session")(asked) ? second : forward();
    });
    expect(await keeper.setUp()).toEqual(expected);
    // It may be this very household.
    expect(await keeper.prepare({ ...lilas, code: "" })).toEqual(failed("set_up_unknown"));
  }
  // The password opens nothing there: it is the household of someone else.
  const wrong = answerWith(401, json, '{"error":"wrong_name_or_password"}');
  newServer.put(async (asked) => (to("POST", "/api/setup")(asked) ? taken : wrong));
  expect(await keeper.setUp()).toEqual(failed("already_set_up"));
  expect(await keeper.prepare({ ...lilas, code: "" })).toHaveProperty("recoveryCode");
});

test("setting up waits for what another tab has begun", async ({ newServer, stranger }) => {
  const { page, keeper } = await prepared(stranger, newServer);
  // The keys of a household that this server had before, in another tab.
  const other = await openKeeper(stranger, newServer);
  await keeperOf(other).open();
  await changeKept(other, [1, 2, 3]);
  const answer = holdAnswer(newServer, asksHousehold);
  const opening = keeperOf(other).open();
  await answer.isReached();
  const founding = keeper.setUp();
  await aMoment();
  expect(count(newServer, "POST /api/setup")).toBe(0);
  answer.release();
  // Its answer was from a server without a household, which takes no keys away.
  expect(await opening).toEqual(failed("server_empty"));
  expect(seen(await founding)).toEqual(home);
  expect(await keptBytes(page)).not.toBeNull();
  expect(await keeper.state()).toBe("signedIn");
});

test("the worker forgets what it prepared once that is of no use", async ({
  newServer,
  stranger,
  browser,
}) => {
  const { keeper } = await prepared(stranger, newServer);
  const others = await Promise.all([newStranger(browser), newStranger(browser)]);
  const [{ keeper: second }, { keeper: third }] = [
    await prepared(others[0] as BrowserContext, newServer),
    await prepared(others[1] as BrowserContext, newServer),
  ];
  const code = await newServer.code();
  // The household is there, and its keys are kept. Only opening it failed.
  newServer.put(instead(asksHousehold, null));
  expect(await keeper.setUp()).toEqual(failed("unreachable"));
  newServer.put((_, forward) => forward());
  expect(await keeper.setUp()).toEqual(failed("not_prepared"));
  expect(seen(await keeper.open())).toEqual(home);
  // Someone else was first.
  expect(await second.setUp()).toEqual(failed("already_set_up"));
  expect(await second.setUp()).toEqual(failed("not_prepared"));
  expect(await third.checkCode(code)).toEqual(failed("already_set_up"));
  expect(await third.setUp()).toEqual(failed("not_prepared"));
  await Promise.all(others.map((other) => other.close()));
});

test("what a stopped worker had sent is not prepared anew while its fate is not known", async ({
  newServer,
  stranger,
}) => {
  const keeper = keeperOf(await openKeeper(stranger, newServer));
  const input = { ...lilas, code: await newServer.code(), sentBefore: true };
  newServer.put(() => Promise.resolve(null));
  expect(await keeper.prepare(input)).toEqual(failed("unreachable"));
  expect(await keeper.setUp()).toEqual(failed("not_prepared"));
  newServer.put((_, forward) => forward());
  expect(await keeper.prepare(input)).toHaveProperty("recoveryCode");
  expect(seen(await keeper.setUp())).toEqual(home);
  await keeper.signOut();
  // Now the server has one.
  expect(await keeper.prepare(input)).toEqual(failed("set_up_before"));
  expect(await keeper.setUp()).toEqual(failed("not_prepared"));
});
