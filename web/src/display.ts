// Blackboard or whiteboard: the member's choice. `public/display.js` applies it before the first
// paint; this changes it afterwards. `styles/tokens.css` gives the colours of each.
import { useSyncExternalStore } from "react";
import { keep, kept } from "./device";

/** The blackboard, the whiteboard, or what the device says. */
export type Display = "dark" | "light" | "device";

const readers = new Set<() => void>();
const device = window.matchMedia("(prefers-color-scheme: dark)");

function chosen(): Display {
  const value = kept("display");
  return value === "dark" || value === "light" ? value : "device";
}

function shown(): Exclude<Display, "device"> {
  const display = chosen();
  if (display !== "device") {
    return display;
  }
  return device.matches ? "dark" : "light";
}

/** Puts the choice on the page, and tells those who show it. */
function show(): void {
  const display = chosen();
  if (display === "device") {
    delete document.documentElement.dataset.display;
  } else {
    document.documentElement.dataset.display = display;
  }
  for (const reader of readers) {
    reader();
  }
}

// Another tab has changed what is kept.
window.addEventListener("storage", show);

function subscribe(reader: () => void) {
  readers.add(reader);
  device.addEventListener("change", reader);
  return () => {
    readers.delete(reader);
    device.removeEventListener("change", reader);
  };
}

function choose(display: Display): void {
  keep("display", display === "device" ? null : display);
  show();
}

/** The member's choice, and how to change it. */
export function useDisplay(): [Display, (display: Display) => void] {
  return [useSyncExternalStore(subscribe, chosen), choose];
}

/** The display that is on the screen now. */
export function useShownDisplay(): Exclude<Display, "device"> {
  return useSyncExternalStore(subscribe, shown);
}
