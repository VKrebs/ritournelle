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

/** Nobody is signed in here any more. A reason that is on the screen already stays. */
function showSignedOut(why: Failure | null): void {
  if (session.at !== "signedOut" || (session.why === null && why !== null)) {
    show({ at: "signedOut", why });
  }
}

/**
 * Asks who is here, and opens their household. The keeper does one step after the other, so the
 * last answer is the newest, also if this is asked twice.
 */
async function look(): Promise<void> {
  if (session.at === "unknown") {
    show({ ...session, again: true });
  }
  try {
    const state = await keeper.state();
    if (state === "signedIn") {
      await open();
    } else if (state === "signedOut") {
      showSignedOut(null);
    } else {
      show({ at: "new" });
    }
  } catch (error) {
    const failure = failureOf(error);
    if (session.at === "signedIn" && failure !== "unreachable") {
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
  try {
    const household = await keeper.open();
    // Another tab may have signed out meanwhile.
    if (session.at === "signedIn") {
      show({ at: "signedIn", household, opening: false, failure: null });
    }
  } catch (error) {
    const failure = failureOf(error);
    if (failure === "signed_out") {
      showSignedOut(failure);
    } else if (session.at === "signedIn") {
      show({ ...session, opening: false, failure });
    }
  }
}

/** Whether the word that someone signed in here is still to come from our own `signIn`. */
let ownWord = false;

/** Someone signed in or out, in this tab or another. */
function follow(): void {
  if (!keeper.seemsSignedIn()) {
    // At once, so that nothing of the household stays on the screen.
    showSignedOut(null);
  } else if (ownWord) {
    ownWord = false;
    return;
  }
  void look();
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

/** What `keeper.signIn` takes, with the decision of a person about an older state. */
type SignIn = (
  userName: string,
  password: string,
  options: { acceptOlder: boolean },
) => Promise<Household>;
const askToSignIn: SignIn = keeper.signIn;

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
    const household = await askToSignIn(userName, password, { acceptOlder });
    show({ at: "signedIn", household, opening: false, failure: null });
  } catch (error) {
    ownWord = false;
    throw error;
  }
}

/** Signs out. It is rejected only if someone is still signed in then. */
export async function signOut(): Promise<void> {
  try {
    await keeper.signOut();
    showSignedOut(null);
  } catch (error) {
    const failure = failureOf(error);
    if (failure !== "session_left" && failure !== "not_deleted") {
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
