// What the lists of settings need on a phone.
import type { Page } from "@playwright/test";

/**
 * The choices that a closed list would cut off, each tried as the only one of its list: those of
 * every list of the screen, or these texts in the lists of formats.
 *
 * Of the first choice of these, "28/12/2026 (same as country)", the value must be whole. The rest may
 * be cut off with larger text or in a longer language: the opened list, which the browser draws,
 * shows it.
 */
export function cutChoices(page: Page, texts?: string[]) {
  return page.evaluate((texts) => {
    const lists = [...document.querySelectorAll<HTMLSelectElement>("select")];
    return lists.flatMap((list) => {
      const ofFormats = list.closest("details") !== null;
      if (texts && !ofFormats) {
        return [];
      }
      return (texts ?? [...list.options].map(({ text }) => text)).filter((text) => {
        // A list that is left to take its own width is as wide as its choice needs.
        const trial = list.cloneNode() as HTMLSelectElement;
        trial.append(new Option(ofFormats ? text.split(" (")[0] : text));
        trial.style.width = "max-content";
        trial.style.maxWidth = "none";
        list.after(trial);
        const needed = trial.offsetWidth;
        trial.remove();
        return needed > list.offsetWidth;
      });
    });
  }, texts);
}

/**
 * Scrolls each list of the screen under each area of a phone's navigation, and gives the areas whose
 * taps the list would take.
 */
export function coveredAreas(page: Page) {
  return page.evaluate(() => {
    // Room above, so that the first lists come down to the navigation too.
    const main = document.querySelector("main") as HTMLElement;
    main.style.paddingBlockStart = `${innerHeight}px`;
    const middle = (element: Element) => {
      const { left, top, width, height } = element.getBoundingClientRect();
      return { x: left + width / 2, y: top + height / 2 };
    };
    const found: string[] = [];
    for (const list of document.querySelectorAll("select")) {
      for (const area of document.querySelectorAll("nav a")) {
        scrollBy(0, middle(list).y - middle(area).y);
        const { x, y } = middle(area);
        const names = `${area.textContent} and ${list.labels[0]?.textContent}`;
        const { left, right, top, bottom } = list.getBoundingClientRect();
        if (x < left || x > right || y < top || y > bottom) {
          found.push(`not in the same place: ${names}`);
        } else if (!area.contains(document.elementFromPoint(x, y))) {
          found.push(`covered: ${names}`);
        }
      }
    }
    main.style.paddingBlockStart = "";
    scrollTo(0, 0);
    return found;
  });
}
