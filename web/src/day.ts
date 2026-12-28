// The calendar day on this device, which changes while the app is open or asleep.
import { useSyncExternalStore } from "react";

const minute = 60_000;

const readers = new Set<() => void>();
let day: Date | undefined;
/** The day's date and the zone that it starts in. */
let named: string | undefined;
let timer: number | undefined;

/** The same object until the day changes, as `useSyncExternalStore` needs. */
function currentDay(): Date {
  const now = new Date();
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  // Not the moment alone: the 28th in Honolulu starts at the same one as the 29th in Kiritimati. The
  // zone too, as this object would give another date in the next one.
  const name = start.toString();
  if (day === undefined || named !== name) {
    day = start;
    named = name;
  }
  return day;
}

/** Has the readers look at the day again, and sets the timer for the next look. */
function look(): void {
  for (const reader of readers) {
    reader();
  }
  window.clearTimeout(timer);
  const now = new Date();
  // Of the calendar, as some days have 23 or 25 hours. A timer that comes early is set again.
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  // Within a minute in any case: a device may sleep and wake with the page in front, which then
  // hears nothing, and whose timer has stood still.
  timer = window.setTimeout(look, Math.min(midnight.getTime() - now.getTime(), minute));
}

// The clock is also looked at as soon as the page is back: seen again, in use again, or out of the
// browser's cache of pages.
const returns = [
  [document, "visibilitychange"],
  [window, "focus"],
  [window, "pageshow"],
] as const;

function subscribe(reader: () => void): () => void {
  readers.add(reader);
  if (readers.size === 1) {
    for (const [target, event] of returns) {
      target.addEventListener(event, look);
    }
    look();
  }
  return () => {
    readers.delete(reader);
    if (readers.size === 0) {
      for (const [target, event] of returns) {
        target.removeEventListener(event, look);
      }
      window.clearTimeout(timer);
    }
  };
}

/** The day it is now on this device, at its start. */
export function useDay(): Date {
  return useSyncExternalStore(subscribe, currentDay);
}
