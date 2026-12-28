// The country whose dates, times, numbers and weeks are used, and what the member chose instead of
// its habits: kept on the device. Without a country, `language.ts` asks the browser.
import { useSyncExternalStore } from "react";
import { announce, subscribe } from "./changes";
import { keep, kept } from "./device";
import { type Personal, personalChoices, regions } from "./formats";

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

/** The name that each personal choice is kept under. */
const keptAs = {
  firstDay: "first-day",
  dates: "dates",
  hours: "hours",
  numbers: "numbers",
} as const satisfies Record<keyof Personal, string>;

const parts = Object.keys(keptAs) as (keyof Personal)[];

let read: { values: string; personal: Personal } | undefined;

/** The personal choices: the same object until one of them changes. */
export function chosenPersonal(): Personal {
  const found = parts.map((part) => kept(keptAs[part]));
  const values = JSON.stringify(found);
  if (read?.values !== values) {
    const personal = Object.fromEntries(
      parts.flatMap((part, at) => {
        // Another version of the app may have kept what is no choice in this one.
        const choice = personalChoices[part].find((choice) => String(choice) === found[at]);
        return choice === undefined ? [] : [[part, choice]];
      }),
    ) as Personal;
    read = { values, personal };
  }
  return read.personal;
}

/** Changes the parts that are named. `undefined` gives a part back to the country. */
function choosePersonal(change: Partial<Personal>): void {
  for (const part of parts) {
    if (part in change) {
      const choice = change[part];
      keep(keptAs[part], choice === undefined ? null : String(choice));
    }
  }
  announce();
}

/** What the member chose instead of the habits of the country, and how to change it. */
export function usePersonal(): [Personal, (change: Partial<Personal>) => void] {
  return [useSyncExternalStore(subscribe, chosenPersonal), choosePersonal];
}
