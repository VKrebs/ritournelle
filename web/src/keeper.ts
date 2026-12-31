// What the screens ask to sign in, to sign out and to see the household. A worker does it, which
// holds every secret (`keeper/worker.ts`), so that the screen always answers. What comes back is
// plain data.
//
// Every step is rejected with a `Failed`: `failureOf` gives the word, which `keeper/messages.ts`
// lists with what it means for the person.
import { keep, kept } from "./device";
import {
  type Asked,
  type Change,
  channelName,
  Failed,
  type Failure,
  type Household,
  type SetUpInput,
  type State,
  type Steps,
  type Told,
} from "./keeper/messages";

export {
  type Change,
  Failed,
  type Failure,
  failureOf,
  type Household,
  type Member,
  type Question,
  type SetUpInput,
  type State,
  type Unread,
  type UnreadReason,
} from "./keeper/messages";

type Waiting = { resolve(result: unknown): void; reject(failed: Failed): void };

/** How long the browser may take to begin the worker, as for any other file. */
const patience = 30_000;

type Helper = {
  ask(step: keyof Steps, input?: unknown): Promise<unknown>;
  /** Settles once the worker has all of its files, or did not get them. */
  loaded: Promise<void>;
};

let helper: Helper | undefined;
let following = false;
let count = 0;

/** Begins the worker, if there is none. */
function help(): Helper {
  if (!following) {
    following = true;
    followTabs();
  }
  helper ??= begin();
  return helper;
}

function begin(): Helper {
  const name = `ritournelle-keeper-${Math.random()}`;
  const worker = new Worker(new URL("./keeper/worker.ts", import.meta.url), {
    type: "module",
    name,
  });
  const waiting = new Map<number, Waiting>();
  const over = new AbortController();
  let begun = false;
  let setLoaded = () => {};
  const loaded = new Promise<void>((resolve) => (setLoaded = resolve));

  /** Nothing comes from this worker any more. The next step begins another. */
  const end = (failure: Failure) => {
    window.clearTimeout(late);
    if (helper === mine) {
      helper = undefined;
    }
    worker.terminate();
    over.abort();
    setLoaded();
    for (const { reject } of waiting.values()) {
      reject(new Failed(failure));
    }
    waiting.clear();
  };
  const late = window.setTimeout(() => end("not_loaded"), patience);

  const settle = (id: number) => {
    const one = waiting.get(id);
    waiting.delete(id);
    return one;
  };

  worker.onmessage = ({ data }: MessageEvent<Told>) => {
    switch (data.kind) {
      case "begun":
        begun = true;
        window.clearTimeout(late);
        // The worker holds this lock as long as it runs. So we get it when the worker is gone,
        // which nothing else says if the browser ended it.
        navigator.locks
          ?.request(name, { signal: over.signal }, () => end("failed"))
          .catch(() => {});
        break;
      case "loaded":
        setLoaded();
        break;
      case "here":
        setMark(data.signedIn);
        break;
      case "done":
        settle(data.id)?.resolve(data.result);
        break;
      case "failed":
        settle(data.id)?.reject(new Failed(data.failure, data.seconds, data.question));
        break;
      case "broken":
        // Here, as the worker does not live long enough to be heard.
        console.error(`The keeper stopped: ${data.name}.`);
        end("failed");
        break;
    }
  };
  worker.onerror = () => end(begun ? "failed" : "not_loaded");

  const mine: Helper = {
    ask: (step, input) =>
      new Promise((resolve, reject) => {
        const id = ++count;
        waiting.set(id, { resolve, reject });
        worker.postMessage({ id, step, input } satisfies Asked);
      }),
    loaded,
  };
  return mine;
}

const ask = <Step extends keyof Steps>(step: Step, input?: Parameters<Steps[Step]>[0]) =>
  help().ask(step, input) as ReturnType<Steps[Step]>;

/** The name of the mark in `device.ts` that someone is signed in here. */
const mark = "signedIn";
/** Only for what a worker says, of this tab or another: only they know. */
const setMark = (signedIn: boolean) => keep(mark, signedIn ? "yes" : null);

const readers = new Set<(change: Change) => void>();

/** Hears from the workers of every tab, also from its own. */
function followTabs(): void {
  const tabs = new BroadcastChannel(channelName);
  tabs.onmessage = ({ data }: MessageEvent<Change>) => {
    setMark(data === "signedIn" || data === "keysLeft");
    for (const reader of readers) {
      reader(data);
    }
  };
}

export const keeper = {
  /**
   * Loads everything, so that it is there when it is needed. Settles once that is done, or failed:
   * then the step that needs it says so.
   */
  start: (): Promise<void> => help().loaded,

  /**
   * Whether someone seems to be signed in here, to draw the first screen without waiting. Only
   * `state` knows: ask it at once, and draw again if it says something else.
   */
  seemsSignedIn: (): boolean => kept(mark) !== null,

  /**
   * Who is here. If nobody is signed in, it fails when the server does not answer, or another tab.
   */
  state: (): Promise<State> => ask("state"),

  /**
   * Whether this device keeps the keys of someone, or may do so. It asks no server and no other
   * tab: for a page that compares what it shows with what is so.
   */
  keepsKeys: (): Promise<boolean> => ask("keepsKeys"),

  /** Whether this is the setup code. A household that is prepared takes it for its own. */
  checkCode: (code: string): Promise<void> => ask("checkCode", code),

  /**
   * Makes a household that no server knows yet. It takes as long as a password does. What was made
   * before goes, unless the server may have it: then it fails with `set_up_unknown`. If the worker
   * that sent it has stopped, `sentBefore` makes this one ask the server first.
   */
  prepare: (input: SetUpInput): Promise<{ recoveryCode: string }> => ask("prepare", input),

  /** Sets up the server with what was prepared. After a failure, ask again: it sends the same. */
  setUp: (): Promise<Household> => ask("setUp"),

  /**
   * Signs in. Whoever was signed in on this browser is signed out first. If the server lacks changes
   * that this device has seen, or has another household, it fails with a `question`. Only after a
   * person said yes to it, go on with its `accept`. If the server then gives something else, it asks
   * again.
   */
  signIn: (
    userName: string,
    password: string,
    { accept = null }: { accept?: Uint8Array | null } = {},
  ): Promise<Household> => ask("signIn", { userName, password, accept }),

  /** The household of whoever is signed in, as the server has it now. */
  open: (): Promise<Household> => ask("open"),

  /**
   * Removes the keys from this device, also if another tab does not answer, and says so to
   * `follow`. Then it tells the server, which can take long: someone may have signed in again by the
   * time that this settles. The keys are gone too if it fails with `session_left`, but perhaps not
   * with `not_deleted`.
   */
  signOut: (): Promise<void> => ask("signOut"),

  /**
   * Calls `changed` after someone signed in or out, in this tab or another, or their session
   * ended. Gives the function that ends it.
   */
  follow(changed: (change: Change) => void): () => void {
    readers.add(changed);
    return () => {
      readers.delete(changed);
    };
  },
};
