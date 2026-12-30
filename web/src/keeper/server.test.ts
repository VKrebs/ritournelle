import assert from "node:assert/strict";
import { test } from "node:test";
import { Failed, type Failure } from "./messages.ts";
import { askBytes, askState, tell } from "./server.ts";

/** Lets `fetch` answer once with this, or fail, and gives what was asked. */
function answers(answer: Response | Error) {
  const asked: { address: string; options: RequestInit }[] = [];
  globalThis.fetch = async (address, options) => {
    asked.push({ address: String(address), options: options ?? {} });
    if (answer instanceof Error) {
      throw answer;
    }
    return answer;
  };
  return asked;
}

const json = (status: number, body: string, headers: Record<string, string> = {}) =>
  new Response(body, { status, headers: { "content-type": "application/json", ...headers } });
const refusal = (status: number, error: string) => json(status, JSON.stringify({ error }));
const page = (status: number) =>
  new Response("<!doctype html><p>Log in</p>", {
    status,
    headers: { "content-type": "text/html; charset=utf-8" },
  });
const bytes = (type = "application/octet-stream") =>
  new Response(new Uint8Array([1, 2]), { headers: { "content-type": type } });

async function failureOf(asks: Promise<unknown>): Promise<[Failure, number | null]> {
  try {
    await asks;
  } catch (error) {
    assert.ok(error instanceof Failed, String(error));
    return [error.failure, error.seconds];
  }
  return assert.fail("It did not fail.");
}

test("only our server's own words sign a device out", async () => {
  const cases: [string, Response | Error, Failure][] = [
    ["the session is over", refusal(401, "not_signed_in"), "signed_out"],
    ["a wrong password", refusal(401, "wrong_name_or_password"), "wrong"],
    ["another word of ours", refusal(401, "something_new"), "failed"],
    ["the right word with another status", refusal(403, "not_signed_in"), "failed"],
    ["the right word from a broken server", refusal(500, "not_signed_in"), "unreachable"],
    [
      "more than the word",
      json(401, '{"error":"not_signed_in","login":"https://sso.example.org"}'),
      "unreachable",
    ],
    ["the login page of a proxy", page(401), "unreachable"],
    [
      "our words with another type",
      new Response('{"error":"not_signed_in"}', { status: 401 }),
      "unreachable",
    ],
    ["the API of a proxy", json(401, '{"message":"Unauthorized"}'), "unreachable"],
    ["something that is no JSON", json(401, "not_signed_in"), "unreachable"],
    ["nothing", json(401, "null"), "unreachable"],
    ["a word that is none", json(401, '{"error":["not_signed_in"]}'), "unreachable"],
    ["no answer", new TypeError("Failed to fetch"), "unreachable"],
    ["none in time", new DOMException("Too late.", "TimeoutError"), "unreachable"],
  ];
  for (const [what, answer, failure] of cases) {
    answers(answer);
    assert.deepEqual(await failureOf(askBytes("GET", "/api/household")), [failure, null], what);
  }
});

test("each refusal of the server has a meaning for people", async () => {
  const cases: [number, string, Failure][] = [
    [403, "wrong_code", "wrong_code"],
    [403, "wrong_origin", "wrong_origin"],
    [409, "already_set_up", "already_set_up"],
    [409, "too_new", "server_too_old"],
    [409, "wrong_time", "wrong_time"],
    // The body came too slowly.
    [408, "too_slow", "unreachable"],
    [503, "unavailable", "unreachable"],
    [500, "internal", "unreachable"],
    [400, "bad_request", "failed"],
    [413, "too_large", "failed"],
    [404, "not_found", "failed"],
  ];
  for (const [status, error, failure] of cases) {
    answers(refusal(status, error));
    const asks = tell("POST", "/api/setup", new Uint8Array());
    assert.deepEqual(await failureOf(asks), [failure, null], error);
  }
});

test("the server says how long to wait", async () => {
  for (const [after, seconds] of [
    [{ "retry-after": "27" }, 27],
    // Ours always says it. Without it, the longest that it asks for.
    [{}, 30],
    [{ "retry-after": "Wed, 30 Dec 2026 12:00:00 GMT" }, 30],
    [{ "retry-after": "-5" }, 30],
    // Nobody is sent away for a year.
    [{ "retry-after": "31536000" }, 30],
    [{ "retry-after": "9".repeat(400) }, 30],
  ] as const) {
    answers(json(429, '{"error":"wait"}', after));
    const asks = askBytes("POST", "/api/session", new Uint8Array());
    assert.deepEqual(await failureOf(asks), ["wait", seconds]);
  }
});

test("an answer that is not ours counts as none", async () => {
  // A login page may come with any status, and in the place of any answer.
  for (const answer of [page(200), page(404), bytes("text/html"), new Response(null)]) {
    answers(answer);
    assert.deepEqual(await failureOf(askBytes("GET", "/api/household")), ["unreachable", null]);
  }
  for (const answer of [page(200), new Response(null, { status: 200 })]) {
    answers(answer);
    assert.deepEqual(await failureOf(tell("DELETE", "/api/session")), ["unreachable", null]);
  }
  for (const answer of [page(200), json(200, "{}"), json(200, '{"state":"other"}')]) {
    answers(answer);
    assert.deepEqual(await failureOf(askState()), ["unreachable", null]);
  }
});

test("answers are read, and requests go only to our server as it wants them", async () => {
  let asked = answers(bytes());
  const sent = new Uint8Array([7]);
  assert.deepEqual(await askBytes("POST", "/api/session/work", sent), new Uint8Array([1, 2]));
  const [{ address, options }] = asked as [(typeof asked)[number]];
  assert.equal(address, "/api/session/work");
  const { method, body, headers, credentials, redirect, cache, signal } = options;
  assert.deepEqual(
    { method, body, headers, credentials, redirect, cache },
    {
      method: "POST",
      body: sent,
      headers: { "content-type": "application/octet-stream" },
      credentials: "same-origin",
      redirect: "error",
      cache: "no-store",
    },
  );
  // Nothing waits for ever.
  assert.ok(signal instanceof AbortSignal);

  asked = answers(new Response(null, { status: 204 }));
  await tell("DELETE", "/api/session");
  assert.deepEqual(asked[0]?.options.headers, {});
  assert.equal(asked[0]?.options.body, undefined);

  for (const state of ["new", "signed_out", "signed_in"]) {
    answers(json(200, JSON.stringify({ state })));
    assert.equal(await askState(), state);
  }
});

test("a server that says nothing is given up after a while", async (t) => {
  const waits: number[] = [];
  t.mock.method(AbortSignal, "timeout", (milliseconds: number) => {
    waits.push(milliseconds);
    return AbortSignal.abort(new DOMException("Too late.", "TimeoutError"));
  });
  // As a browser does: nothing comes until the signal does.
  globalThis.fetch = (_, options) =>
    new Promise((_, reject) => {
      const { signal } = options as { signal: AbortSignal };
      if (signal.aborted) {
        reject(signal.reason);
      }
    });
  assert.deepEqual(await failureOf(askBytes("GET", "/api/household")), ["unreachable", null]);
  assert.deepEqual(await failureOf(tell("DELETE", "/api/session", undefined, 5_000)), [
    "unreachable",
    null,
  ]);
  assert.deepEqual(waits, [30_000, 5_000]);
});

test("an answer without an end is given up", async () => {
  let [sent, ended] = [0, false];
  // It does end, so that a failure of this test does not take all of the memory.
  const endless = (type: string) =>
    new Response(
      new ReadableStream({
        pull: (stream) => {
          sent += 1024 * 1024;
          stream.enqueue(new Uint8Array(1024 * 1024));
          if (sent >= 64 * 1024 * 1024) {
            stream.close();
          }
        },
        cancel: () => {
          ended = true;
        },
      }),
      { headers: { "content-type": type } },
    );
  answers(endless("application/octet-stream"));
  assert.deepEqual(await failureOf(askBytes("GET", "/api/household")), ["damaged", null]);
  assert.ok(ended && sent < 40 * 1024 * 1024, `${sent}`);
  [sent, ended] = [0, false];
  answers(endless("application/json"));
  assert.deepEqual(await failureOf(askState()), ["unreachable", null]);
  assert.ok(ended);
});
