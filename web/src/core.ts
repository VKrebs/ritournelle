// The only module that knows the generated package. The worker of the keeper is the only one that
// loads it: the page itself never waits for it.
import init, * as rules from "./core/pkg/ritournelle_core.js";

export type Core = typeof rules;

let loading: Promise<Core> | undefined;

/** Loads the shared rules on the first call, and again only after a failure. */
export function loadCore(): Promise<Core> {
  loading ??= init().then(
    () => rules,
    (error: unknown) => {
      loading = undefined;
      throw error;
    },
  );
  return loading;
}
