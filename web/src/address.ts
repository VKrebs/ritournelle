// The address that the app shows, and moving to another one without loading the page again.
import { useSyncExternalStore } from "react";

const readers = new Set<() => void>();

function subscribe(reader: () => void) {
  readers.add(reader);
  // Back and Forward.
  window.addEventListener("popstate", reader);
  return () => {
    readers.delete(reader);
    window.removeEventListener("popstate", reader);
  };
}

/** The path of the current address, with one slash at its end ignored: `/calendar/` is `/calendar`. */
function address(): string {
  const path = window.location.pathname;
  return path !== "/" && path.endsWith("/") ? path.slice(0, -1) : path;
}

/** The path of the current address, such as `/calendar`. */
export function useAddress(): string {
  return useSyncExternalStore(subscribe, address);
}

/** Shows an address from its top. The current one again adds nothing to the history. */
export function goTo(path: string): void {
  if (path === address()) {
    window.scrollTo(0, 0);
    return;
  }
  window.history.pushState(null, "", path);
  window.scrollTo(0, 0);
  for (const reader of readers) {
    reader();
  }
}
