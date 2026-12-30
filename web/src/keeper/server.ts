// Asks our server, and tells its own answers from those of anything in between: a proxy with a
// login page, the network of a hotel, or a server that is broken.
import { Failed, type Failure } from "./messages.ts";

/** Longer than this, and the server counts as not reached. A phone may be slow, but answers. */
const patience = 30_000;

/** The longest that the server lets someone wait: `PAUSE` in `crates/server/src/sign_in.rs`. */
const longestWait = 30;

/**
 * What the refusals of the server mean, with the status that each comes with. Above all, only this
 * one answer signs a device out. The server lists them in `Refused::answer` of its `api.rs`.
 */
const meanings: Record<string, Failure> = {
  "401 not_signed_in": "signed_out",
  "401 wrong_name_or_password": "wrong",
  "403 wrong_code": "wrong_code",
  "403 wrong_origin": "wrong_origin",
  "408 too_slow": "unreachable",
  "409 already_set_up": "already_set_up",
  "409 too_new": "server_too_old",
  "409 wrong_time": "wrong_time",
  "429 wait": "wait",
};

/** An answer of the kind that is wanted, or why there is none. */
async function ask(method: string, address: string, body?: Uint8Array): Promise<Response> {
  const response = await fetch(address, {
    method,
    body: body as BodyInit | undefined,
    headers: body === undefined ? {} : { "content-type": "application/octet-stream" },
    credentials: "same-origin",
    // Our server sends nobody elsewhere.
    redirect: "error",
    cache: "no-store",
    signal: AbortSignal.timeout(patience),
  }).catch(notReached);
  if (!response.ok) {
    throw await refusal(response);
  }
  return response;
}

function notReached(): never {
  throw new Failed("unreachable");
}

async function refusal(response: Response): Promise<Failed> {
  const said = await json(response);
  // Ours says one word, and nothing else.
  const ours =
    typeof said === "object" &&
    said !== null &&
    Object.keys(said).join() === "error" &&
    "error" in said;
  if (!ours || response.status >= 500) {
    return new Failed("unreachable");
  }
  const failure = meanings[`${response.status} ${said.error}`] ?? "failed";
  if (failure !== "wait") {
    return new Failed(failure);
  }
  const seconds = response.headers.get("retry-after") ?? "";
  return new Failed(failure, /^\d+$/.test(seconds) ? Number(seconds) : longestWait);
}

const isOfType = (response: Response, type: string) =>
  (response.headers.get("content-type") ?? "").split(";")[0]?.trim() === type;

/** `undefined` for what is no JSON. */
async function json(response: Response): Promise<unknown> {
  if (!isOfType(response, "application/json")) {
    return undefined;
  }
  return response.json().catch(() => undefined);
}

/** Asks for a message. */
export async function askBytes(
  method: string,
  address: string,
  body?: Uint8Array,
): Promise<Uint8Array> {
  const response = await ask(method, address, body);
  if (!isOfType(response, "application/octet-stream")) {
    return notReached();
  }
  return new Uint8Array(await response.arrayBuffer().catch(notReached));
}

/** Tells the server something that it answers with nothing but that it is done. */
export async function tell(method: string, address: string, body?: Uint8Array): Promise<void> {
  const { status } = await ask(method, address, body);
  if (status !== 204) {
    notReached();
  }
}

/** Whether the server is new, or knows who asks. */
export async function askState(): Promise<"new" | "signed_out" | "signed_in"> {
  const said = await json(await ask("GET", "/api/session"));
  const state = typeof said === "object" && said !== null && "state" in said ? said.state : null;
  if (state !== "new" && state !== "signed_out" && state !== "signed_in") {
    return notReached();
  }
  return state;
}
