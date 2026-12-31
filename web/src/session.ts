// Who is here, for the screens: whether someone is signed in on this device, and their household.
// The keeper knows it. This asks the keeper, and asks again when the answer may be another one.
import { useSyncExternalStore } from "react";
import { type Day, useDay } from "./day";
import { type Change, Failed, type Failure, failureOf, type Household, keeper } from "./keeper";

export type Session =
  /** Nobody knows yet, and nothing says that someone was signed in. */
  | { at: "asking" }
  /** Nobody knows, for this reason. `again` while the keeper is being asked once more. */
  | { at: "unknown"; failure: Failure; again: boolean }
  /** This server has no household yet. `emptied`: this device was in one there. */
  | { at: "new"; emptied: boolean }
  /**
   * `why` is what the person should know of how it came to this. `telling` while the server still
   * has to hear of the sign-out.
   */
  | { at: "signedOut"; why: Failure | null; telling: boolean }
  /** Someone signed out, but the browser did not delete the keys. Only a page that is loaded again
   *  can do more. */
  | { at: "keysLeft" }
  /** The areas are shown at once. The household follows, or the reason why it does not. */
  | { at: "signedIn"; household: Household | null; opening: boolean; failure: Failure | null };

type SignedIn = Extract<Session, { at: "signedIn" }>;

const nothingYet: SignedIn = { at: "signedIn", household: null, opening: true, failure: null };

let session: Session = keeper.seemsSignedIn() ? nothingYet : { at: "asking" };

/**
 * Goes up each time that someone signs in or out, as far as this tab knows. An answer to what was
 * asked before that is outdated, as the keeper does not do everything in order.
 */
let turn = 0;
/** Whether someone is signing in or setting up in this tab: how that ends says who is here. */
let entering = false;
/** The sign-out that was asked for here last, until it is over or someone signs in again. */
let leaving: object | null = null;

const readers = new Set<() => void>();

function subscribe(reader: () => void): () => void {
  readers.add(reader);
  return () => {
    readers.delete(reader);
  };
}

function show(next: Session): void {
  session = next;
  for (const reader of readers) {
    reader();
  }
}

/** Nobody is signed in here any more. A reason that is on the screen already stays. */
function showSignedOut(why: Failure | null): void {
  turn += 1;
  if (why === "not_deleted") {
    show({ at: "keysLeft" });
  } else {
    const before = session.at === "signedOut" ? session.why : null;
    show({ at: "signedOut", why: before ?? why, telling: leaving !== null });
  }
}

/** Asks who is here, and opens their household. */
async function look(): Promise<void> {
  if (session.at === "keysLeft") {
    return;
  }
  if (session.at === "unknown") {
    show({ ...session, again: true });
  }
  const asked = turn;
  try {
    const state = await keeper.state();
    if (asked !== turn) {
      return;
    }
    if (state === "signedIn") {
      await open();
    } else if (state === "signedOut") {
      showSignedOut(null);
    } else {
      show({ at: "new", emptied: state === "emptied" });
    }
  } catch (error) {
    if (asked !== turn) {
      return;
    }
    const failure = failureOf(error);
    if (session.at === "signedIn" && failure !== "unreachable" && failure !== "other_tab") {
      // The keeper itself does not run. The areas do.
      show({ ...session, opening: false, failure });
    } else if (session.at !== "signedOut") {
      // Whoever has just signed out can try to sign in: that says the same, if it is still so.
      show({ at: "unknown", failure, again: false });
    }
  }
}

async function open(): Promise<void> {
  const before = session.at === "signedIn" ? session : nothingYet;
  show({ ...before, opening: true });
  const asked = turn;
  try {
    const household = await keeper.open();
    if (asked === turn) {
      leaving = null;
      show({ at: "signedIn", household, opening: false, failure: null });
    }
  } catch (error) {
    if (asked !== turn) {
      return;
    }
    const failure = failureOf(error);
    if (failure === "signed_out" || failure === "not_deleted") {
      showSignedOut(failure);
    } else {
      const household = failure === "server_empty" ? null : before.household;
      show({ ...before, household, opening: false, failure });
    }
  }
}

/** Someone signed in or out, in this tab or another. */
function follow(change: Change): void {
  if (change === "signedIn") {
    if (!entering && !(session.at === "signedIn" && session.household !== null)) {
      void look();
    }
  } else if (change === "keysLeft") {
    showSignedOut("not_deleted");
  } else if (session.at !== "new" && session.at !== "keysLeft") {
    // At once, so that nothing of the household stays on the screen. The keeper is not asked: of a
    // storage that it cannot read, it says that someone may be signed in. On a new server the word
    // is about the keys of an earlier household, which the first start clears away.
    showSignedOut(change === "sessionOver" ? "signed_out" : null);
  }
}

/** Something may have changed for the better: only then is a failure tried again by itself. */
function tryFailed(): void {
  const failed =
    session.at === "unknown"
      ? !session.again
      : session.at === "signedIn" && session.failure !== null && !session.opening;
  if (failed && document.visibilityState === "visible") {
    void look();
  }
}

/**
 * The page is seen again. While it was put away, no word of another tab may have reached it. The
 * mark on the device shows that, without asking the server.
 */
async function lookAgain(): Promise<void> {
  const signedIn = keeper.seemsSignedIn();
  if (session.at === "signedIn" && !signedIn) {
    // Unless only the mark is gone, as someone cleared their choices.
    const asked = turn;
    const stays = await keeper.keepsKeys().catch(() => true);
    if (!stays && asked === turn) {
      showSignedOut(null);
      return;
    }
  } else if (session.at === "signedOut" && signedIn && !entering && leaving === null) {
    void look();
    return;
  }
  tryFailed();
}

/** Finds out who is here. Call it once, after the first drawing, which does not wait for it. */
export function startSession(): void {
  keeper.follow(follow);
  document.addEventListener("visibilitychange", () => void lookAgain());
  window.addEventListener("pageshow", ({ persisted }) => void (persisted && lookAgain()));
  window.addEventListener("online", tryFailed);
  void look();
}

/** Tries again, as the person asks for it. */
export const tryAgain = (): void => void look();

/** Lets someone in. If that fails, it says who is here all the same, and is rejected. */
async function enter(step: () => Promise<Household>): Promise<void> {
  turn += 1;
  entering = true;
  leaving = null;
  try {
    const household = await step();
    turn += 1;
    show({ at: "signedIn", household, opening: false, failure: null });
  } catch (error) {
    if (failureOf(error) === "not_deleted") {
      // The keys of whoever was here before.
      showSignedOut("not_deleted");
    }
    throw error;
  } finally {
    entering = false;
  }
}

/**
 * Signs in, or is rejected as `keeper.signIn` is. `accept` is what a person said yes to, if they were
 * asked.
 */
export async function signIn(
  userName: string,
  password: string,
  accept: Uint8Array | null,
): Promise<void> {
  try {
    await enter(() => keeper.signIn(userName, password, { accept }));
  } catch (error) {
    if (session.at !== "keysLeft" && keeper.seemsSignedIn()) {
      // In another tab, meanwhile.
      void look();
    }
    throw error;
  }
}

/**
 * This server has a household by now, from someone else or from another tab. `sentBefore`: or from
 * here, as one was sent and no answer came.
 */
export const setUpAlready = (sentBefore: boolean): void =>
  showSignedOut(sentBefore ? "set_up_before" : "already_set_up");

/** Sets up the server with what was prepared, or is rejected as `keeper.setUp` is. */
export async function setUp(sentBefore: boolean): Promise<void> {
  try {
    await enter(keeper.setUp);
  } catch (error) {
    const failure = failureOf(error);
    if (failure !== "not_deleted" && keeper.seemsSignedIn()) {
      // The household is there, and its keys are kept. Only opening it failed.
      return look();
    }
    if (failure === "already_set_up") {
      // Not the one that was sent, as the keeper has tried its password.
      setUpAlready(false);
    } else if (failure === "not_prepared" && !["new", "emptied"].includes(await keeper.state())) {
      // The server may have taken what was sent before the worker stopped.
      setUpAlready(sentBefore);
    }
    throw error;
  }
}

/**
 * Signs out. The sign-in screen is there as soon as the keys are gone. How it ends after that is of
 * interest only until someone signs in here again. It is rejected if someone is still signed in.
 */
export async function signOut(): Promise<void> {
  const mine = {};
  leaving = mine;
  // The household may still be on its way.
  turn += 1;
  const wasEmpty = session.at === "signedIn" && session.failure === "server_empty";
  let why: Failure | null = null;
  try {
    await keeper.signOut();
  } catch (error) {
    why = failureOf(error);
  }
  if (leaving !== mine) {
    return;
  }
  leaving = null;
  if (why !== null && why !== "session_left" && why !== "not_deleted") {
    void look();
    throw new Failed(why);
  }
  showSignedOut(why);
  if (wasEmpty) {
    // Nobody can sign in to a server without a household.
    void look();
  }
}

export function useSession(): Session {
  return useSyncExternalStore(subscribe, () => session);
}

/** The household, once it is open. */
export function useHousehold(): Household | null {
  const session = useSession();
  return session.at === "signedIn" ? session.household : null;
}

/** The day it is for the household, or on this device until its time zone is known. */
export function useToday(): Day {
  return useDay(useHousehold()?.timeZone ?? undefined);
}
