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
