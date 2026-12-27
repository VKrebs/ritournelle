// The only module that knows the generated package, so the rest of the page does not depend on it.
import init, { version } from "./core/pkg/ritournelle_core.js";

export type Core = {
  version(): string;
};

let loading: Promise<Core> | undefined;

/** Loads the shared rules on the first call; later calls get the same result, failure included. */
export function loadCore(): Promise<Core> {
  loading ??= init().then(() => ({ version }));
  return loading;
}
