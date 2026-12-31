// The keeper itself: it runs beside the screen, and is the only part of the app that holds
// passwords, keys and what opens them. Nothing of them goes to the page, into a log or into an
// address, except the recovery code, once. The page talks to it through `../keeper.ts`.
//
// It does one thing at a time. Whatever changes who is signed in, or what is kept, also waits for
// the other tabs: so nothing newer is written over, and no late answer of the server brings back
// the cookie of an earlier session. But nothing waits for ever, and signing out hardly at all.
import { type Core, loadCore } from "../core.ts";
import { deviceName } from "./device-name.ts";
import { settledPassword, settledUserName } from "./form.ts";
import {
  type Asked,
  type Change,
  channelName,
  Failed,
  type Failure,
  failureOf,
  type Household,
  isFailure,
  type Steps,
  type Told,
  type UnreadReason,
} from "./messages.ts";
import { askBytes, askState, patience, tell } from "./server.ts";
import * as store from "./store.ts";

declare const self: DedicatedWorkerGlobalScope;

type Founding = InstanceType<Core["Founding"]>;
type Attempt = InstanceType<Core["Attempt"]>;

/** A household that is ready to be set up. */
let founding:
  | {
      made: Founding;
      code: string;
      /** Whether it was sent, and the server did not say that it is not there. */
      sent: boolean;
      /** Whether this device keeps its keys, as the server said that it is there. */
      kept: boolean;
      /** Whether it ever did. */
      own: boolean;
    }
  | undefined;

/** It holds the password's keys, the recovery code and the setup code: no longer than needed. */
function forgetFounding(): void {
  founding?.made.free();
  founding = undefined;
}

/** The most that a step waits for the other tabs: a little more than the longest of theirs. */
const longestStep = 4 * patience + 10_000;
/** The same for signing out, which goes on then all the same. */
const soon = 3_000;
/** How long it may take to end a session that is of no use, after a failure. */
const tidying = 5_000;

/** How often someone signed in here, in this tab or another. */
let entered = 0;

const device = deviceName(navigator.userAgent);
const tabs = new BroadcastChannel(channelName);
tabs.onmessage = ({ data }: MessageEvent<Change>) => {
  if (data === "signedIn") {
    entered += 1;
  } else {
    store.signedOutElsewhere();
  }
};

const steps: Steps = {
  async state() {
    // Without waiting for anyone, if there is no doubt.
    if (await hasKeys()) {
      here(true);
      return "signedIn";
    }
    return alone(async () => {
      if (await hasKeys()) {
        here(true);
        return "signedIn";
      }
      here(false);
      // A session without the keys is of no use: the password brings both.
      if ((await askState()) !== "new") {
        return "signedOut";
      }
      return (await store.read()).known === null ? "new" : "emptied";
    });
  },

  keepsKeys: hasKeys,

  async checkCode(code) {
    const core = await rules();
    await tell("POST", "/api/setup/code", core.check_code(code)).catch((error: unknown) => {
      if (failureOf(error) === "already_set_up") {
        forgetFounding();
      }
      throw error;
    });
    if (founding !== undefined) {
      founding.code = code;
    }
  },

  async prepare(input) {
    const { code, householdName, timeZone, firstDay, name, userName, password } = input;
    const core = await rules();
    if (founding?.sent) {
      throw new Failed("set_up_unknown");
    }
    // The worker that sent it is gone. Another one would come with a recovery code that opens
    // nothing, if the server took the first.
    if (founding === undefined && input.sentBefore && (await askState()) !== "new") {
      throw new Failed("set_up_before");
    }
    const [user, secret] = [settledUserName(userName), settledPassword(password)];
    const made = new core.Founding(householdName, timeZone, firstDay, name, user, secret);
    forgetFounding();
    founding = { made, code, sent: false, kept: false, own: false };
    return { recoveryCode: made.recovery_code() };
  },

  async setUp() {
    const core = await rules();
    if (founding === undefined) {
      throw new Failed("not_prepared");
    }
    return alone(async () => {
      const ready = founding;
      if (ready === undefined) {
        throw new Failed("not_prepared");
      }
      if (!ready.kept) {
        // Another tab may have set up this server, or signed in, since this was prepared: its keys
        // stay. Keys that were left by a household which the server lost do not count.
        if (!ready.own && (await hasKeys()) && (await askState()) !== "new") {
          forgetFounding();
          throw new Failed("already_set_up");
        }
        const since = await leave();
        await sendSetUp(ready);
        // Without waiting for what the server gives: this device made all of it.
        await keep(core, ready.made.kept(), since).catch(async (error: unknown) => {
          await endSession(tidying).catch(() => {});
          throw error;
        });
        ready.kept = true;
        ready.own = true;
        arrived();
      }
      const household = await openKept(core, cookieRefused).catch((error: unknown) => {
        const failure = failureOf(error);
        if (failure === "signed_out" || failure === "cookie_refused") {
          // Then it is sent again, which gives another session.
          ready.kept = false;
        } else {
          // The household is there, and what is kept opens it.
          forgetFounding();
        }
        throw error;
      });
      forgetFounding();
      return household;
    });
  },

  async signIn({ userName, password, accept }) {
    const core = await rules();
    const user = settledUserName(userName);
    const work = await askBytes("POST", "/api/session/work", core.ask_work(user));
    const attempt = new core.Attempt(user, settledPassword(password), work);
    return new Promise((resolve, reject) => {
      alone(async () => {
        const { household, lock } = await signInWith(core, attempt, accept);
        forgetFounding();
        // The person is in. The other steps wait for the rest, as its answer could bring back a
        // cookie.
        resolve(household);
        if (lock !== undefined) {
          await tell("PUT", "/api/account/password-lock", lock).catch(() => {});
        }
      })
        .catch(reject)
        .finally(() => attempt.free());
    });
  },

  async open() {
    const core = await rules();
    return alone(() => openKept(core));
  },

  async signOut() {
    // First, as the person wants the keys gone from this device, whether or not the server hears
    // it. What another tab does later cannot bring them back: see `store.write`.
    const left = await alone(() => forget("signedOut"), soon)
      .catch((error: unknown) => {
        if (failureOf(error) !== "other_tab") {
          throw error;
        }
        return forget("signedOut");
      })
      .then(
        () => null,
        (error: unknown) => failed(error),
      );
    const before = entered;
    // This waits its turn, so that its late answer takes the cookie of nobody else.
    const ended = await alone(async () => {
      // Nobody can sign in over keys that are still there.
      if (left !== null || !(await isSomeoneIn(before))) {
        await endSession();
      }
    }).then(
      () => true,
      () => false,
    );
    if (left !== null) {
      throw left;
    }
    if (!ended) {
      throw new Failed("session_left");
    }
  },
};

/**
 * Whether someone signed in since the keys were removed. Then the earlier session is over already:
 * see `signInWith`.
 */
async function isSomeoneIn(before: number): Promise<boolean> {
  return store.read().then(
    // Without a storage, another tab has its keys for itself, and only its word tells.
    ({ kept, since }) => kept !== null || (since.stored === null && entered !== before),
    // Nobody signs in over a storage that cannot be read.
    () => false,
  );
}

/** Whether someone is signed in here: what this device keeps says so, not the server. */
async function hasKeys(): Promise<boolean> {
  // Of a storage that cannot be read, nobody may say that no keys are in it.
  return store.read().then(
    ({ kept }) => kept !== null,
    () => true,
  );
}

/** The shared rules, for a page that may use them: only one that nobody on the way can change. */
async function rules(): Promise<Core> {
  if (!self.isSecureContext) {
    throw new Failed("insecure");
  }
  return loadCore().catch(() => {
    throw new Failed("not_loaded");
  });
}

/**
 * Runs this while no other tab does the same. If that takes too long, as a tab was put to sleep in
 * the middle of something, it is not run.
 */
async function alone<T>(run: () => Promise<T>, within = longestStep): Promise<T> {
  // Without HTTPS there are no locks, but nobody can sign in then.
  if (navigator.locks === undefined) {
    return run();
  }
  let begun = false;
  const signal = AbortSignal.timeout(within);
  const running = navigator.locks.request("ritournelle", { signal }, () => {
    begun = true;
    return run();
  });
  return running.catch((error: unknown) => {
    throw begun ? error : new Failed("other_tab");
  });
}

/**
 * Sends a household, the same bytes each time, so that the server knows them if its answer was
 * lost. From then on it is the only one, until the server says that it did not take it.
 */
async function sendSetUp(ready: NonNullable<typeof founding>): Promise<void> {
  const sentBefore = ready.sent;
  ready.sent = true;
  try {
    await tell("POST", "/api/setup", ready.made.message(ready.code, device));
  } catch (error) {
    const failure = failureOf(error);
    if (failure === "already_set_up") {
      return signInToOwn(ready, error);
    }
    // Only a server without a household asks for its code. Any other refusal is about this message
    // alone, and says nothing of what was sent before.
    ready.sent = failure === "unreachable" || (failure !== "wrong_code" && sentBefore);
    throw error;
  }
}

/**
 * The server is set up already, perhaps with this very household, if it started again before we
 * heard its answer: it has no setup code any more, but then it knows the password.
 */
async function signInToOwn(ready: NonNullable<typeof founding>, refusal: unknown): Promise<void> {
  try {
    await askBytes("POST", "/api/session", ready.made.sign_in(device));
  } catch (error) {
    if (failureOf(error) === "wrong") {
      // It is of no use to anyone.
      forgetFounding();
      throw refusal;
    }
    throw error;
  }
}

/** Signs in, and gives the household and the member's keys locked again, if that is needed. */
async function signInWith(core: Core, attempt: Attempt, accept: Uint8Array | null) {
  // The server would keep the earlier session for 90 days, as nobody could end it any more.
  await endSession();
  const since = await leave();
  const { known: knew } = await store.read();
  try {
    const signedIn = await askBytes("POST", "/api/session", attempt.message(device));
    const unlocked = attempt.unlock(signedIn);
    const everything = await askBytes("GET", "/api/household").catch(cookieRefused);
    // Kept only once it has opened everything.
    const opened = asked(core, () =>
      core.open_new(unlocked, everything, knew ?? undefined, accept ?? new Uint8Array()),
    );
    const { household, kept } = taken(opened);
    await keep(core, kept, since);
    arrived();
    return { household, lock: attempt.lock_again(unlocked, kept) };
  } catch (error) {
    const known = failed(error);
    if (known.failure !== "wrong" && known.failure !== "wait") {
      // A session without keys is of no use to anyone but a thief.
      await endSession(tidying).catch(() => {});
    }
    throw known;
  }
}

/** Removes the keys of whoever was signed in here before, and gives what `keep` needs. */
async function leave(): Promise<store.Since> {
  if (await hasKeys()) {
    const left = await store.remove();
    if (left === "keys") {
      word("keysLeft");
      throw new Failed("not_deleted");
    }
    here(false);
    word("signedOut");
  }
  return (await store.read()).since;
}

/** Keeps the keys, unless someone signed out since the step began. */
async function keep(core: Core, kept: Uint8Array, since: store.Since): Promise<void> {
  if (!(await store.write({ kept, known: core.known(kept) }, since))) {
    throw new Failed("signed_out");
  }
  here(true);
}

/** Just after the server opened a session, it can only not know it if the browser lost it. */
function cookieRefused(error: unknown): never {
  throw failureOf(error) === "signed_out" ? new Failed("cookie_refused") : error;
}

function asItIs(error: unknown): never {
  throw error;
}

/**
 * Asks for everything, checks it with what is kept, and keeps what is known from now on. If the
 * server does not answer with it, `refused` says what that means.
 */
async function openKept(core: Core, refused = asItIs): Promise<Household> {
  const { kept: before, since } = await store.read();
  if (before === null) {
    throw new Failed("signed_out");
  }
  const everything = await askBytes("GET", "/api/household").catch(async (error: unknown) => {
    // The only failure that makes the device forget: our server says that the session is over.
    if (failureOf(error) === "signed_out") {
      // So does one that has lost its data, or that started without it. It knows nobody.
      if ((await askState()) === "new") {
        throw new Failed("server_empty");
      }
      await forget("sessionOver");
    }
    return refused(error);
  });
  const { household, kept } = taken(asked(core, () => core.open(before, everything)));
  await keep(core, kept, since);
  return household;
}

type Opened = ReturnType<Core["open"]>;

/** Runs a step of the shared rules that says more than a word if it refuses something. */
function asked<T>(core: Core, run: () => T): T {
  try {
    return run();
  } catch (error) {
    if (!(error instanceof core.Refusal)) {
      throw error;
    }
    const [code, accept, missing] = [error.code(), error.offered(), error.missing()];
    error.free();
    if (!isFailure(code)) {
      throw new Error("The shared rules gave a word that nobody knows.");
    }
    throw new Failed(code, null, accept === undefined ? null : { accept, missing });
  }
}

/** Copies what was opened out of the shared rules, and lets them forget it. */
function taken(opened: Opened): { household: Household; kept: Uint8Array } {
  try {
    const household: Household = {
      name: opened.name() ?? null,
      timeZone: opened.time_zone() ?? null,
      firstDay: opened.first_day() ?? null,
      me: opened.me(),
      members: copies(opened.members(), (member) => ({
        id: member.id(),
        name: member.name() ?? null,
        manager: member.manager(),
      })),
      unread: copies(opened.unread(), (unread) => ({
        of: unread.of() ?? null,
        why: unread.why() as UnreadReason,
        by: unread.by() ?? null,
      })),
    };
    return { household, kept: opened.kept() };
  } finally {
    opened.free();
  }
}

function copies<One extends { free(): void }, Copy>(list: One[], copy: (one: One) => Copy): Copy[] {
  return list.map((one) => {
    try {
      return copy(one);
    } finally {
      one.free();
    }
  });
}

/** Ends the session that the browser has, if it has one. */
async function endSession(within?: number): Promise<void> {
  await tell("DELETE", "/api/session", undefined, within).catch((error: unknown) => {
    if (failureOf(error) !== "signed_out") {
      throw error;
    }
  });
}

/** Removes the keys, and tells every tab why. It fails if some may still be there. */
async function forget(why: "signedOut" | "sessionOver"): Promise<void> {
  const left = await store.remove();
  if (left !== "keys") {
    here(false);
  }
  word(left === "nothing" ? why : "keysLeft");
  if (left !== "nothing") {
    throw new Failed("not_deleted");
  }
}

/** Tells every tab that someone signed in. */
function arrived(): void {
  entered += 1;
  word("signedIn");
}

/** Tells every tab, also this one. */
const word = (change: Change) => tabs.postMessage(change);

/** What went wrong, if it was foreseen. The shared rules say it with a word. */
function failed(error: unknown): Failed {
  if (error instanceof Failed) {
    return error;
  }
  if (isFailure(error)) {
    return new Failed(error satisfies Failure);
  }
  throw error;
}

const say = (told: Told) => self.postMessage(told);
const here = (signedIn: boolean) => say({ kind: "here", signedIn });

async function answer({ id, step, input }: Asked): Promise<void> {
  try {
    const run = steps[step] as (input: unknown) => Promise<unknown>;
    say({ kind: "done", id, result: await run(input) });
  } catch (error) {
    const { failure, seconds, question } = failed(error);
    say({ kind: "failed", id, failure, seconds, question });
  }
}

/** Nobody knows what state the shared rules are in after a crash, so the page ends this worker. */
function broken(error: unknown): Promise<never> {
  // Only the kind of the error, as its text could hold something that nobody may read.
  say({ kind: "broken", name: error instanceof Error ? error.name : "unknown" });
  // Whatever waits is not begun.
  return new Promise(() => {});
}

/** These wait for nothing that another step does in this tab, nor for the shared rules. */
const atOnce: (keyof Steps)[] = ["state", "keepsKeys", "signOut"];

let doing: Promise<void> = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<Asked>) => {
  if (atOnce.includes(data.step)) {
    answer(data).catch(broken);
  } else {
    doing = doing.then(() => answer(data)).catch(broken);
  }
};

// The page asks for this lock too, and gets it only if this worker stops: the browser says nothing
// else about a worker that it ended.
if (navigator.locks === undefined) {
  say({ kind: "begun" });
} else {
  navigator.locks.request(self.name, () => {
    say({ kind: "begun" });
    return new Promise(() => {});
  });
}
// At once, so that a tab which is left open has all of its build when a newer one takes over. A
// step that needs them asks for them again.
loadCore().then(
  () => say({ kind: "loaded" }),
  () => say({ kind: "loaded" }),
);
