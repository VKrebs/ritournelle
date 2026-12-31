// A worker that answers what a test wants, for what the real one says only after a crime or a
// crash. The page cannot tell the two apart.
import type { Page } from "@playwright/test";
import type { Failure, Household, State } from "../src/keeper/messages.ts";

type SignedIn =
  | Household
  | { failure: Failure; seconds?: number; question?: { missing: number; accept: Uint8Array } };

export type Answers = {
  state?: State | { failure: Failure };
  checkCode?: null | { failure: Failure };
  prepare?: { recoveryCode: string } | { failure: Failure };
  setUp?: Household | { failure: Failure };
  open?: Household | { failure: Failure };
  /** A list has one answer for each time, and the last one from then on. */
  signIn?: SignedIn | SignedIn[];
  /** `null` once it is done. */
  signOut?: null | { failure: Failure };
};

/** From the next page on, every step is answered with this, and one without an answer waits. */
export function answerInstead(page: Page, answers: Answers) {
  return page.addInitScript((answers) => {
    window.Worker = class {
      onmessage: ((event: { data: unknown }) => void) | null = null;
      postMessage({ id, step }: { id: number; step: string }) {
        let answer = (answers as Record<string, unknown>)[step];
        if (Array.isArray(answer)) {
          answer = answer.length > 1 ? answer.shift() : answer[0];
        }
        if (answer === undefined) {
          return;
        }
        const failed = answer !== null && typeof answer === "object" && "failure" in answer;
        const data = failed
          ? { kind: "failed", id, seconds: null, question: null, ...answer }
          : { kind: "done", id, result: answer };
        setTimeout(() => this.onmessage?.({ data }));
      }
      terminate() {}
    } as unknown as typeof Worker;
  }, answers);
}
