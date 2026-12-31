// What the app says when the keeper could not do something. `keeper/messages.ts` has the meaning of
// each failure, for those who write these texts.
import type { Failure } from "./keeper";
import type { TextName } from "./language";

/** The sentence for each: what it means, and what the person can do. None can be forgotten. */
export const failureTexts: Record<Failure, TextName> = {
  wrong: "failure.wrong",
  wait: "failure.wait",
  wrong_code: "failure.wrongCode",
  bad_user_name: "failure.badUserName",
  bad_household_name: "failure.badName",
  bad_name: "failure.badName",
  bad_settings: "failure.badSettings",
  signed_out: "failure.signedOut",
  already_set_up: "failure.alreadySetUp",
  set_up_before: "failure.setUpBefore",
  not_prepared: "failure.notPrepared",
  set_up_unknown: "failure.setUpUnknown",
  session_left: "failure.sessionLeft",
  not_deleted: "failure.notDeleted",
  unreachable: "failure.unreachable",
  insecure: "notice.insecure",
  cookie_refused: "failure.cookieRefused",
  wrong_origin: "failure.wrongOrigin",
  server_empty: "failure.serverEmpty",
  other_household: "failure.otherHousehold",
  // While signing in it is a question, which `SignIn.tsx` asks.
  out_of_step: "failure.outOfStep",
  new_household: "signIn.newHousehold",
  lock: "failure.lock",
  damaged: "failure.damaged",
  too_new: "failure.tooNew",
  server_too_old: "failure.serverTooOld",
  wrong_time: "failure.wrongTime",
  too_little_memory: "failure.tooLittleMemory",
  not_loaded: "failure.notLoaded",
  other_tab: "failure.otherTab",
  failed: "failure.failed",
};

/** Whether only loading the page again helps, for which an installed app has no button. */
export const needsLoading = (failure: Failure) => failure === "too_new" || failure === "not_loaded";
