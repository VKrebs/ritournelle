// The country whose dates, times, numbers and weeks are used: the member's choice, kept on the
// device. Without one, `language.ts` asks the browser.
import { useSyncExternalStore } from "react";
import { announce, subscribe } from "./changes";
import { keep, kept } from "./device";
import { regions } from "./formats";

/** The chosen country, or `null`: the one of the device. */
export function chosenRegion(): string | null {
  const region = kept("region");
  // Another version of the app may have kept a country that this one does not have.
  return region !== null && regions.includes(region) ? region : null;
}

function choose(region: string | null): void {
  keep("region", region);
  announce();
}

/** The member's choice, where `null` is "Same as device", and how to change it. */
export function useRegion(): [string | null, (region: string | null) => void] {
  return [useSyncExternalStore(subscribe, chosenRegion), choose];
}
