// Loads the list of common passwords, which only whoever chooses a password needs.
import address from "./common-passwords.txt?url";
import { knowCommon } from "./passwords";

let loading: Promise<void> | undefined;

async function load(): Promise<void> {
  const answer = await fetch(address);
  const list = await answer.text();
  // Something else may answer in the place of the server, such as the login page of a hotel.
  if (!answer.ok || !list.startsWith("From SecLists")) {
    throw new Error("The list of common passwords did not load.");
  }
  knowCommon(list);
}

/** Settles once the list is known. After a failure, the next call tries again. */
export function loadCommon(): Promise<void> {
  loading ??= load().catch((error: unknown) => {
    loading = undefined;
    throw error;
  });
  return loading;
}
