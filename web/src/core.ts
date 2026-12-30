// The only module that knows the generated package. The worker of the keeper is the only one that
// loads it: the page itself never waits for it.
import init, * as rules from "./core/pkg/ritournelle_core.js";
import { patience } from "./keeper/server.ts";

export type Core = typeof rules;

let loading: Promise<Core> | undefined;

function load() {
  const address = new URL("./core/pkg/ritournelle_core_bg.wasm", import.meta.url);
  const file = fetch(address, { signal: AbortSignal.timeout(patience) });
  return init({ module_or_path: file });
}

/** Loads the shared rules on the first call, and again only after a failure. */
export function loadCore(): Promise<Core> {
  loading ??= load().then(
    () => rules,
    (error: unknown) => {
      loading = undefined;
      throw error;
    },
  );
  return loading;
}
