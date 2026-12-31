// Who is here, for the screens: whether someone is signed in on this device, and their household.
// The keeper knows it. This asks the keeper, and asks again when the answer may be another one.
import { useSyncExternalStore } from "react";
import { type Day, useDay } from "./day";
import { type Failure, failureOf, type Household, keeper } from "./keeper";

export type Session =
  /** Nobody knows yet, and nothing says that someone was signed in. */
  | { at: "asking" }
  /** Nobody knows, for this reason. `again` while the keeper is being asked once more. */
  | { at: "unknown"; failure: Failure; again: boolean }
  /** This server has no household yet. */
  | { at: "new" }
  /** `why` is what the person should know of how it came to this. */
  | { at: "signedOut"; why: Failure | null }
  /** The areas are shown at once. The household follows, or the reason why it does not. */
  | { at: "signedIn"; household: Household | null; opening: boolean; failure: Failure | null };

type SignedIn = Extract<Session, { at: "signedIn" }>;

const nothingYet: SignedIn = { at: "signedIn", household: null, opening: true, failure: null };

let session: Session = keeper.seemsSignedIn() ? nothingYet : { at: "asking" };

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

/** How often this tab learnt that nobody is signed in: what was asked before then is outdated. */
let departures = 0;
/** Whether the person asked for it here, so that it needs no explanation. */
let leaving = false;

/**
 * Nobody is signed in here any more. A reason that is on the screen already stays, unless it is
 * that the keys are still there: nothing else matters then.
 */
function showSignedOut(why: Failure | null): void {
  departures += 1;
  if (
    session.at !== "signedOut" ||
    why === "not_deleted" ||
    (session.why === null && why !== null)
  ) {
    show({ at: "signedOut", why });
  }
}

/** Whether the keys could not be deleted. Only a page that is loaded again can do more. */
const keysAreLeft = () => session.at === "signedOut" && session.why === "not_deleted";

/** Asks who is here, and opens their household. */
async function look(): Promise<void> {
  if (keysAreLeft()) {
    return;
  }
  if (session.at === "unknown") {
    show({ ...session, again: true });
  }
  const before = departures;
  try {
    const state = await keeper.state();
    if (state === "signedOut") {
      showSignedOut(null);
    } else if (before !== departures) {
      // Someone signed out meanwhile. If another one signs in, a word of it comes.
      return;
    } else if (state === "signedIn") {
      await open();
    } else {
      show({ at: "new" });
    }
  } catch (error) {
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
  show(session.at === "signedIn" ? { ...session, opening: true } : nothingYet);
  const before = departures;
  try {
    const household = await keeper.open();
    if (before === departures) {
      leaving = false;
      show({ at: "signedIn", household, opening: false, failure: null });
    }
  } catch (error) {
    const failure = failureOf(error);
    if (failure === "signed_out" || failure === "not_deleted") {
      showSignedOut(leaving && failure === "signed_out" ? null : failure);
    } else if (session.at === "signedIn" && before === departures) {
      show({ ...session, opening: false, failure });
    }
  }
}

/** Whether the word that someone signed in here is still to come from our own `signIn`. */
let ownWord = false;

/** Someone signed in or out, in this tab or another. */
function follow(): void {
  if (!keeper.seemsSignedIn()) {
    if (session.at === "new") {
      // It is about the keys of an earlier household, which the first start clears away.
      return;
    }
    // At once, so that nothing of the household stays on the screen. The keeper is not asked: of a
    // storage that it cannot read, it says that someone may be signed in.
    showSignedOut(null);
  } else if (ownWord) {
    ownWord = false;
  } else {
    void look();
  }
}

/** Something may have changed for the better: only then is a failure tried again by itself. */
function lookAgain(): void {
  const failed =
    session.at === "unknown"
      ? !session.again
      : session.at === "signedIn" && session.failure !== null && !session.opening;
  if (failed && document.visibilityState === "visible") {
    void look();
  }
}

/** Finds out who is here. Call it once, after the first drawing, which does not wait for it. */
export function startSession(): void {
  keeper.follow(follow);
  document.addEventListener("visibilitychange", lookAgain);
  window.addEventListener("pageshow", ({ persisted }) => persisted && lookAgain());
  window.addEventListener("online", lookAgain);
  void look();
}

/** Tries again, as the person asks for it. */
export const tryAgain = (): void => void look();

/**
 * Signs in, or is rejected as `keeper.signIn` is. With `acceptOlder` it goes on although the server
 * has an older state than this browser knows: only for a person who was asked, and decided so.
 */
export async function signIn(
  userName: string,
  password: string,
  acceptOlder: boolean,
): Promise<void> {
  ownWord = true;
  try {
    const household = await keeper.signIn(userName, password, { acceptOlder });
    leaving = false;
    show({ at: "signedIn", household, opening: false, failure: null });
  } catch (error) {
    ownWord = false;
    if (failureOf(error) === "not_deleted") {
      // The keys of whoever was here before.
      showSignedOut("not_deleted");
    }
    throw error;
  }
}

/** Someone else set up this server first, or this person did in another tab. */
export const setUpByOther = (): void => showSignedOut("already_set_up");

/** Sets up the server with what was prepared, or is rejected as `keeper.setUp` is. */
export async function setUp(): Promise<void> {
  ownWord = true;
  try {
    const household = await keeper.setUp();
    leaving = false;
    show({ at: "signedIn", household, opening: false, failure: null });
  } catch (error) {
    ownWord = false;
    const failure = failureOf(error);
    if (failure === "not_deleted") {
      // The keys of whoever was here before.
      showSignedOut(failure);
    } else if (keeper.seemsSignedIn()) {
      // The household is there, and its keys are kept. Only opening it failed.
      return look();
    } else if (failure === "already_set_up") {
      setUpByOther();
    } else if (failure === "not_prepared" && (await keeper.state()) !== "new") {
      // The server took what was sent before the worker stopped.
      setUpByOther();
    }
    throw error;
  }
}

/** Signs out. It is rejected only if someone is still signed in then. */
export async function signOut(): Promise<void> {
  leaving = true;
  try {
    await keeper.signOut();
    showSignedOut(null);
  } catch (error) {
    const failure = failureOf(error);
    if (failure !== "session_left" && failure !== "not_deleted") {
      leaving = false;
      throw error;
    }
    showSignedOut(failure);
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
