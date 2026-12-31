import type { Page } from "@playwright/test";

/** As a browser that is told to keep nothing: `localStorage` cannot even be reached. */
export function refuseStorage(page: Page) {
  return page.addInitScript(() => {
    Object.defineProperty(window, "localStorage", {
      get: () => {
        throw new DOMException("Refused.", "SecurityError");
      },
    });
  });
}

/** What is kept in `localStorage`, without the mark that someone is signed in. */
export function choicesKept(page: Page): Promise<Record<string, string>> {
  return page.evaluate(() => {
    const { "ritournelle.signedIn": _, ...choices } = { ...localStorage };
    return choices;
  });
}
