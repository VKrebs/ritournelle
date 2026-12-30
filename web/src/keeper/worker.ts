// The keeper itself: it runs beside the screen, and is the only part of the app that holds
// passwords, keys and what opens them. Nothing of them goes to the page, into a log or into an
// address, except the recovery code, once. The page talks to it through `../keeper.ts`.
//
// It does one thing at a time. Whatever changes who is signed in, or what is kept, also waits for
// the other tabs: so nothing newer is written over, and no late answer of the server brings back
// the cookie of an earlier session.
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
import { askBytes, askState, tell } from "./server.ts";
import * as store from "./store.ts";

declare const self: DedicatedWorkerGlobalScope;

/** A household that is ready to be set up. */
let founding:
  | {
      made: InstanceType<Core["Founding"]>;
      code: string;
      /** Whether the server has taken it. */
      taken: boolean;
    }
  | undefined;

const device = deviceName(navigator.userAgent);
const tabs = new BroadcastChannel(channelName);
tabs.onmessage = ({ data }: MessageEvent<Change>) => {
  if (data === "signedOut") {
    store.trustStorage();
  }
};

const steps: Steps = {
  async state() {
    // What this device keeps says who is signed in here, whether or not the server answers.
    if ((await store.read()) !== null) {
      return "signedIn";
    }
    return alone(async () => {
      if ((await store.read()) !== null) {
        return "signedIn";
      }
      // A session without the keys is of no use: the password brings both.
      return (await askState()) === "new" ? "new" : "signedOut";
    });
  },

  async checkCode(code) {
    const core = await rules();
    await tell("POST", "/api/setup/code", core.check_code(code));
    if (founding !== undefined) {
      founding.code = code;
    }
  },

  async prepare({ code, householdName, timeZone, firstDay, name, userName, password }) {
    const core = await rules();
    const [user, secret] = [settledUserName(userName), settledPassword(password)];
    const made = new core.Founding(householdName, timeZone, firstDay, name, user, secret);
    founding?.made.free();
    founding = { made, code, taken: false };
    return { recoveryCode: made.recovery_code() };
  },

  async setUp() {
    const core = await rules();
    const ready = founding;
    if (ready === undefined) {
      throw new Failed("not_prepared");
    }
    return alone(async () => {
      if (!ready.taken) {
        await sendSetUp(ready.made, ready.code);
        ready.taken = true;
        // Without waiting for what the server gives: this device made all of it.
        await store.write(ready.made.kept());
        tabs.postMessage("signedIn" satisfies Change);
      }
      const household = await openKept(core).catch((error: unknown) => {
        if (failureOf(error) === "signed_out") {
          // Then it is sent again, which gives another session.
          ready.taken = false;
        }
        throw cookieRefused(error);
      });
      ready.made.free();
      founding = undefined;
      return household;
    });
  },

  async signIn({ userName, password }) {
    const core = await rules();
    const user = settledUserName(userName);
    const work = await askBytes("POST", "/api/session/work", core.ask_work(user));
    const attempt = new core.Attempt(user, settledPassword(password), work);
    try {
      return await alone(() => signInWith(core, attempt));
    } finally {
      attempt.free();
    }
  },

  async open() {
    const core = await rules();
    return alone(() => openKept(core));
  },

  async signOut() {
    await alone(async () => {
      // The person wants the keys gone from this device, whether or not the server hears it.
      const ended = await endSession().then(
        () => true,
        () => false,
      );
      if (!(await forget())) {
        throw new Failed("not_deleted");
      }
      if (!ended) {
        throw new Failed("session_left");
      }
    });
  },
};

/** The shared rules, for a page that may use them: only one that nobody on the way can change. */
async function rules(): Promise<Core> {
  if (!self.isSecureContext) {
    throw new Failed("insecure");
  }
  return loadCore().catch(() => {
    throw new Failed("not_loaded");
  });
}

/** Runs this while no other tab does the same. */
async function alone<T>(run: () => Promise<T>): Promise<T> {
  // Without HTTPS there are no locks, but nobody can sign in then.
  return navigator.locks === undefined ? run() : navigator.locks.request("ritournelle", run);
}

/** Sends the same bytes each time, so that the server knows them if its answer was lost. */
async function sendSetUp(made: InstanceType<Core["Founding"]>, code: string): Promise<void> {
  try {
    await tell("POST", "/api/setup", made.message(code, device));
  } catch (error) {
    if (failureOf(error) !== "already_set_up") {
      throw error;
    }
    // Perhaps by this very household, if the server started again before we heard its answer: it
    // has no setup code any more, but then it knows the password.
    try {
      await askBytes("POST", "/api/session", made.sign_in(device));
    } catch (second) {
      throw failureOf(second) === "wrong" ? error : second;
    }
  }
}

async function signInWith(core: Core, attempt: InstanceType<Core["Attempt"]>): Promise<Household> {
  // The server would keep the earlier session for 90 days, as nobody could end it any more.
  await endSession();
  if ((await store.read()) !== null) {
    await forget();
  }
  const signedIn = await askBytes("POST", "/api/session", attempt.message(device));
  try {
    const unlocked = attempt.unlock(signedIn);
    // Kept only once it has opened everything.
    const { household, kept } = open(core, unlocked, await askBytes("GET", "/api/household"));
    await store.write(kept);
    tabs.postMessage("signedIn" satisfies Change);
    await lockAgain(attempt, unlocked, kept);
    return household;
  } catch (error) {
    const known = failed(error);
    if (known.failure !== "unreachable" && known.failure !== "signed_out") {
      // A session without keys is of no use to anyone but a thief.
      await endSession().catch(() => {});
    }
    throw cookieRefused(known);
  }
}

/** So that the next new device takes no list from before now. Whoever signed in is in anyway. */
async function lockAgain(
  attempt: InstanceType<Core["Attempt"]>,
  unlocked: Uint8Array,
  kept: Uint8Array,
): Promise<void> {
  const lock = attempt.lock_again(unlocked, kept);
  if (lock !== undefined) {
    await tell("PUT", "/api/account/password-lock", lock).catch(() => {});
  }
}

/** Just after the server opened a session, it can only not know it if the browser lost it. */
function cookieRefused(error: unknown): unknown {
  return failureOf(error) === "signed_out" ? new Failed("cookie_refused") : error;
}

/** Asks for everything, checks it with what is kept, and keeps what is known from now on. */
async function openKept(core: Core): Promise<Household> {
  const before = await store.read();
  if (before === null) {
    throw new Failed("signed_out");
  }
  const everything = await askBytes("GET", "/api/household").catch(async (error: unknown) => {
    // The only failure that makes the device forget: our server says that the session is over.
    if (failureOf(error) === "signed_out") {
      await forget();
    }
    throw error;
  });
  const { household, kept } = open(core, before, everything);
  await store.write(kept);
  return household;
}

/** Checks and opens what the server gave. What goes to the page is copied out of it. */
function open(core: Core, before: Uint8Array, everything: Uint8Array) {
  const opened = core.open(before, everything);
  const household: Household = {
    name: opened.name() ?? null,
    timeZone: opened.time_zone() ?? null,
    firstDay: opened.first_day() ?? null,
    me: opened.me(),
    members: opened.members().map((member) => ({
      id: member.id(),
      name: member.name() ?? null,
      manager: member.manager(),
    })),
    unread: opened.unread().map((unread) => ({
      of: unread.of() ?? null,
      why: unread.why() as UnreadReason,
      by: unread.by() ?? null,
    })),
  };
  return { household, kept: opened.kept() };
}

/** Ends the session that the browser has, if it has one. */
async function endSession(): Promise<void> {
  await tell("DELETE", "/api/session").catch((error: unknown) => {
    if (failureOf(error) !== "signed_out") {
      throw error;
    }
  });
}

/** Deletes what is kept, and tells every tab. Says whether nothing is left. */
async function forget(): Promise<boolean> {
  const deleted = await store.remove();
  tabs.postMessage("signedOut" satisfies Change);
  return deleted;
}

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

async function answer({ id, step, input }: Asked): Promise<void> {
  try {
    const run = steps[step] as (input: unknown) => Promise<unknown>;
    say({ kind: "done", id, result: await run(input) });
  } catch (error) {
    const { failure, seconds } = failed(error);
    say({ kind: "failed", id, failure, seconds });
  }
}

let doing: Promise<void> = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<Asked>) => {
  doing = doing
    .then(() => answer(data))
    // Nobody knows what state the shared rules are in after a crash. Of the error only the kind
    // is told, as its text could hold something that nobody may read.
    .catch((error: unknown) => {
      say({ kind: "broken", name: error instanceof Error ? error.name : "unknown" });
      // Whatever waits is not begun: the page ends this worker.
      return new Promise(() => {});
    });
};

// The page asks for this lock too, and gets it only if this worker stops: the browser says nothing
// else about a worker that it ended.
navigator.locks?.request(self.name, () => {
  say({ kind: "begun" });
  return new Promise(() => {});
});
// At once, so that a tab which is left open has all of its build when a newer one takes over. A
// step that needs them asks for them again.
loadCore().then(
  () => say({ kind: "loaded" }),
  () => say({ kind: "loaded" }),
);
