// The calendar day on this device, which changes while the app is open or asleep.
import { useSyncExternalStore } from "react";

const readers = new Set<() => void>();
let day: Date | undefined;
let timer: number | undefined;

/** The same object until the day changes, as `useSyncExternalStore` needs. */
function currentDay(): Date {
  const now = new Date();
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (day?.getTime() !== start.getTime()) {
    day = start;
  }
  return day;
}

/** Has the readers look at the day again, and sets the timer for the next midnight. */
function look(): void {
  for (const reader of readers) {
    reader();
  }
  window.clearTimeout(timer);
  const now = new Date();
  // Of the calendar, as some days have 23 or 25 hours. A timer that comes early is set again.
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  timer = window.setTimeout(look, midnight.getTime() - now.getTime());
}

// A device that sleeps stops the timers, so the clock is also looked at when the page is back: seen
// again, in use again, or out of the browser's cache of pages.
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
