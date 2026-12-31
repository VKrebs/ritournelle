// What the page and the worker tell each other. Everything here is plain data, which goes from one
// to the other as a copy: names and settings, never a key.

/**
 * Why something was not done, with what it means for the person, and what helps.
 *
 * None of them takes the keys from the device but `signed_out`. So whoever cannot open their
 * household can always try again, or sign out and in again. After `out_of_step` that leads to a
 * question, as the device remembers how far it knew the household. After `other_household` and
 * `server_empty`, nobody should sign out: this server does not have the household of the device.
 */
export const failures = [
  // What someone typed.
  /** The user name or the password is wrong. The server does not say which. Type them again. */
  "wrong",
  /** Too many wrong tries for this user name. `seconds` says how long to wait. */
  "wait",
  /** This is not the setup code, or the server started again and says a new one. */
  "wrong_code",
  /** This cannot be a user name. */
  "bad_user_name",
  /** This cannot be the name of a household. */
  "bad_household_name",
  /** This cannot be the name of a person. */
  "bad_name",
  /** This is no time zone, or no day of the week. */
  "bad_settings",

  // Where someone stands.
  /** Nobody is signed in here: never, not any more, or since the session ended. Sign in. */
  "signed_out",
  /** This server has a household by now. After `setUp`, it is not the one that was sent: the
   *  password that was chosen does not open it. Sign in, or ask whoever set it up. */
  "already_set_up",
  /** The same, but this page had sent one before the worker stopped, so it is probably that one:
   *  with the password and the recovery code of then. Nothing was prepared. */
  "set_up_before",
  /** Nothing is ready to be set up: the worker stopped since, or it is of no use any more. Only if
   *  `state` is `new`, prepare it again, which gives another recovery code. Otherwise sign in. */
  "not_prepared",
  /** The server may have taken the household that was sent before, so nothing else is prepared in
   *  its place. Send it again first, with `setUp`. */
  "set_up_unknown",
  /** This device has forgotten everything, as asked. But the server was not reached, so it counts
   *  the session until someone signs in here again, or 90 days are over. */
  "session_left",
  /** The session is over, but the browser did not delete the keys, or does not say whether it did.
   *  Clear the data of this site in its settings. Nobody else can sign in here before. */
  "not_deleted",

  // The way to the server.
  /** No answer from our server: no network, a server that is stopped or broken, or something in
   *  between that answers in its place, such as the login page of a hotel. Try again later. */
  "unreachable",
  /** The page was opened without HTTPS, so nobody can sign in. The owner of the server can change
   *  that. */
  "insecure",
  /** The password was right, but the browser did not keep the session: it refuses cookies, or it
   *  is Safari on `http://localhost`. After a set-up, the household is there all the same. */
  "cookie_refused",
  /** The server takes this page for another site: a proxy in front of it changes the address. The
   *  owner of the server can change that. */
  "wrong_origin",

  // What the server gave. Nothing of it is shown, and nothing on the device is changed.
  /** The server has no household at all any more: perhaps its data was not connected as it started.
   *  The keys stay, as they open the household once it is there again. Do not sign out. */
  "server_empty",
  /** The household of the server is not the one that this device is signed in to. An honest server
   *  never does that: one that was set up anew knows no session. */
  "other_household",
  /** The server lacks changes that this device has seen. A backup was restored, or the server is
   *  dishonest: the two look the same. While someone signs in it comes with a `question`. While
   *  someone is signed in it is no backup that was restored as the guide says, as that ends every
   *  session: the data was copied back by hand, or the server is dishonest. */
  "out_of_step",
  /** Only while signing in: this is another household than the one that this device was in before.
   *  The server was set up anew, or it is dishonest. It comes with a `question`. */
  "new_household",
  /** The password was right, but the member's keys do not open with it: the server's copy is
   *  damaged, or it is dishonest. */
  "lock",
  /** What the server gave, or what the device kept, is damaged or false. */
  "damaged",

  // Versions and clocks.
  /** A newer version of the app wrote what is there. Load the page again. */
  "too_new",
  /** This page is newer than its server, which needs the upgrade too. */
  "server_too_old",
  /** The clock of this device or of the server is wrong. */
  "wrong_time",

  // This device.
  /** There is too little memory for the work of a password. Close other apps and pages. */
  "too_little_memory",
  /** A part of the app could not be loaded. Load the page again. */
  "not_loaded",
  /** Another tab of the app holds things up and does not answer. Close it, and try again. */
  "other_tab",
  /** Something went wrong here that has no other name, or the worker stopped, which too little
   *  memory can cause. Try again. */
  "failed",
] as const;

export type Failure = (typeof failures)[number];

/** What a person has to decide about before `signIn` goes on. */
export type Question = {
  /** How many changes to the list of members the server lacks at least. */
  missing: number;
  /** What a yes accepts, for `signIn`: this very list or household, and no other. */
  accept: Uint8Array;
};

/** What every step of the keeper is rejected with. */
export class Failed extends Error {
  readonly failure: Failure;
  /** How long to wait, after `wait`. */
  readonly seconds: number | null;
  /** What to decide about, after `out_of_step` and `new_household` while signing in. */
  readonly question: Question | null;

  constructor(failure: Failure, seconds: number | null = null, question: Question | null = null) {
    super(failure);
    this.failure = failure;
    this.seconds = seconds;
    this.question = question;
  }
}

/** The failure that a step was rejected with. Whatever else went wrong is `failed`. */
export function failureOf(error: unknown): Failure {
  return error instanceof Failed ? error.failure : "failed";
}

/** The shared rules say with such a word why they refuse something. */
export function isFailure(word: unknown): word is Failure {
  return failures.some((failure) => failure === word);
}

/**
 * `new`: this server has no household yet. `emptied`: it has none, but this device was in one there,
 * so its data may only not be connected. `signedIn` is also said if the browser does not let its
 * storage be read: keys may be in it. Then `open` fails, and signing out is what helps.
 */
export type State = "new" | "emptied" | "signedOut" | "signedIn";

/**
 * Why something of the household cannot be read. The first four are signs of a dishonest server, or
 * of a backup that was restored; `other_list` can also come from the member named in `by`.
 */
export type UnreadReason =
  /** This device has seen a later one. */
  | "older"
  /** This device has seen another one with the same number. */
  | "swapped"
  /** It belongs to another list of members: `by` signed it, or nobody is known to have. */
  | "other_list"
  /** There is none, though there should be. */
  | "missing"
  /** This device does not have the key to it. */
  | "missing_key"
  /** It is newer than what this device knows of the members. */
  | "older_list"
  /** A newer version of the app wrote it. */
  | "too_new"
  /** It is damaged or false. */
  | "broken";

export type Unread = {
  /**
   * Whose name it is, by `id`, or `null` for the name and settings of the household. Someone who is
   * not among the members is a former one.
   */
  of: string | null;
  why: UnreadReason;
  by: string | null;
};

export type Member = {
  id: string;
  /** `null` if it cannot be read. */
  name: string | null;
  manager: boolean;
};

export type Household = {
  /** These three are `null` if the settings cannot be read. */
  name: string | null;
  timeZone: string | null;
  /** From 1 for Monday to 7 for Sunday. */
  firstDay: number | null;
  /** Which of the members is signed in here, by `id`. */
  me: string;
  /** Those who belong to it now. */
  members: Member[];
  unread: Unread[];
};

export type SetUpInput = {
  /** The setup code, as it was typed. */
  code: string;
  householdName: string;
  timeZone: string;
  firstDay: number;
  /** What the others call the person who sets it up. */
  name: string;
  userName: string;
  password: string;
  /** Whether a household was sent before, as far as the page knows: the worker may have stopped. */
  sentBefore?: boolean;
};

/** What the page can ask the worker to do. */
export type Steps = {
  state(): Promise<State>;
  keepsKeys(): Promise<boolean>;
  checkCode(code: string): Promise<void>;
  prepare(input: SetUpInput): Promise<{ recoveryCode: string }>;
  setUp(): Promise<Household>;
  signIn(input: {
    userName: string;
    password: string;
    accept: Uint8Array | null;
  }): Promise<Household>;
  open(): Promise<Household>;
  signOut(): Promise<void>;
};

export type Asked = { id: number; step: keyof Steps; input: unknown };

export type Told =
  /** The worker runs. While it does, it holds the lock of its own name. */
  | { kind: "begun" }
  /** It has all the files that it needs, or could not get them. */
  | { kind: "loaded" }
  /** Whether someone is signed in here, whenever the worker learns it. */
  | { kind: "here"; signedIn: boolean }
  | { kind: "done"; id: number; result: unknown }
  | {
      kind: "failed";
      id: number;
      failure: Failure;
      seconds: number | null;
      question: Question | null;
    }
  /**
   * Something went wrong that nobody foresaw. The page writes down its kind, and begins another
   * worker.
   */
  | { kind: "broken"; name: string };

/** The channel on which every tab hears that someone signed in or out. */
export const channelName = "ritournelle";

export type Change =
  | "signedIn"
  /** Someone signed out: the keys are gone. */
  | "signedOut"
  /** The server said that the session is over: the keys are gone. */
  | "sessionOver"
  /** The session is over, or somebody ended it, but the browser did not delete the keys. */
  | "keysLeft";
