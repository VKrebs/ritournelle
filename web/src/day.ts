// The calendar day, on this device or in a time zone, which changes while the app is open or asleep.
import { useSyncExternalStore } from "react";
import { dateIn } from "./formats.ts";

/**
 * A date of the Gregorian calendar, with months from 1 to 12. It is three numbers, not a moment, so
 * that no time zone can move it.
 */
export type Day = { year: number; month: number; day: number };

/** The day of this moment: in the device's zone without one, or with one that it does not know. */
export function dayAt(moment: Date, zone?: string): Day {
  const there = zone === undefined ? undefined : dateIn(zone, moment);
  return (
    there ?? { year: moment.getFullYear(), month: moment.getMonth() + 1, day: moment.getDate() }
  );
}

const minute = 60_000;

const readers = new Set<() => void>();
/** The day last given out for each zone that was asked for. */
const days = new Map<string | undefined, Day>();
let timer: number | undefined;

/** The same object until the day of the zone changes, as `useSyncExternalStore` needs. */
export function currentDay(zone?: string): Day {
  const now = dayAt(new Date(), zone);
  const last = days.get(zone);
  if (last?.year === now.year && last.month === now.month && last.day === now.day) {
    return last;
  }
  days.set(zone, now);
  return now;
}

/** Has the readers look at the day again, and sets the timer for the next look. */
function look(): void {
  for (const reader of readers) {
    reader();
  }
  window.clearTimeout(timer);
  const now = new Date();
  // Of the calendar, as some days have 23 or 25 hours. A timer that comes early is set again. It is
  // the device's midnight: that of another zone is seen within a minute.
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  // Within a minute in any case: a device may sleep and wake with the page in front, which then
  // hears nothing, and whose timer has stood still.
  timer = window.setTimeout(look, Math.min(midnight.getTime() - now.getTime(), minute));
}

// The clock is also looked at as soon as the page is back: seen again, in use again, or out of the
// browser's cache of pages. A function, as Node has no page and yet loads this file for its tests.
const returns = () =>
  [
    [document, "visibilitychange"],
    [window, "focus"],
    [window, "pageshow"],
  ] as const;

function subscribe(reader: () => void): () => void {
  readers.add(reader);
  if (readers.size === 1) {
    for (const [target, event] of returns()) {
      target.addEventListener(event, look);
    }
    look();
  }
  return () => {
    readers.delete(reader);
    if (readers.size === 0) {
      for (const [target, event] of returns()) {
        target.removeEventListener(event, look);
      }
      window.clearTimeout(timer);
    }
  };
}

/** The day it is now, in this time zone or else on this device. */
export function useDay(zone?: string): Day {
  return useSyncExternalStore(subscribe, () => currentDay(zone));
}
