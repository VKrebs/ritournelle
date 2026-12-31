// The language of the app: which one, the texts in it, and the formats that go with them.
import { useSyncExternalStore } from "react";
import { announce, subscribe } from "./changes";
import type { Day } from "./day";
import { followOtherTabs, keep, kept } from "./device";
import { formatText } from "./format";
import { deviceRegion, type Formats, formatsFor } from "./formats";
import english from "./languages/en.json";
import { languagesByName } from "./names";
import { preferredLanguage } from "./preferred";
import { chosenPersonal, chosenRegion } from "./region";

export type TextName = keyof typeof english;

declare const fromLanguageFiles: unique symbol;

/**
 * A text that came from the language files. A component asks for this type in what people read or
 * hear, so that TypeScript refuses a string written in the code.
 */
export type Text = string & { readonly [fromLanguageFiles]: true };

type Texts = Record<TextName, string>;

// English comes with the app, so that there is always a text to show. Every other file in the
// folder is a language of its own, which the page loads only for a browser that asks for it. The
// service worker keeps them all on the device.
const others = Object.fromEntries(
  Object.entries(
    import.meta.glob<Texts>(["./languages/*.json", "!./languages/en.json"], { import: "default" }),
  ).map(([path, load]) => [path.slice("./languages/".length, -".json".length), load]),
);

export const languages: readonly string[] = ["en", ...Object.keys(others)];

/** The language that is on the screen. */
let current: { language: string; texts: Texts } = { language: "en", texts: english };
/** The language that was asked for last, which is on the screen once its file has arrived. */
let wanted: string | undefined;

/** The chosen language, or `null`: the one of the device. */
function chosenLanguage(): string | null {
  const language = kept("language");
  // Another version of the app may have kept a language that this one does not have.
  return language !== null && languages.includes(language) ? language : null;
}

/** Whether a page could be had now: without one, loading again would end on the browser's error. */
function serverAnswers(): Promise<boolean> {
  return fetch("/api/health", { cache: "no-store" }).then(
    (answer) => answer.ok,
    () => false,
  );
}

/**
 * Puts on the screen the language that is chosen now, or else the browser's. Its file is loaded
 * first, so that the language, the texts, the page's `lang` and the formats change together.
 */
async function show(tapped: boolean): Promise<void> {
  const language = chosenLanguage() ?? preferredLanguage(navigator.languages, languages);
  const asked = language === wanted;
  wanted = language;
  // At once: what is chosen, and the country, do not wait for a file.
  announce();
  // A tap asks again, as an earlier try may have failed.
  if (asked && !tapped) {
    return;
  }
  const load = others[language];
  let texts: Texts;
  try {
    texts = load === undefined ? english : await load();
  } catch (error) {
    console.error(error);
    // After an upgrade of the server, the file of this build is gone: the next page names one that
    // is there. Only after a tap, never as the page opens, so that it cannot load for ever. Another
    // language may be asked for while the server is being asked.
    if (tapped && (await serverAnswers()) && language === wanted) {
      window.location.reload();
    }
    // Until then, what is on the screen stays; an app in English is better than an empty page.
    return;
  }
  // Another language may have been asked for meanwhile.
  if (language !== wanted) {
    return;
  }
  current = { language, texts };
  document.documentElement.lang = language;
  announce();
}

/** Loads the texts, and says on the page which language they are in. Call it before drawing. */
export async function startLanguage(): Promise<void> {
  document.documentElement.lang = current.language;
  await show(false);
}

// Another tab may have chosen a language or a country.
followOtherTabs(() => void show(false));
window.addEventListener("languagechange", () => void show(false));

function choose(language: string | null): void {
  keep("language", language);
  void show(true);
}

/** The languages of the app, each by its own name, as a list offers them. */
export function useLanguageNames(): { value: string; label: Text; lang: string }[] {
  const { language } = useFormats();
  return languagesByName(languages, language).map(({ code, name }) => ({
    value: code,
    label: name,
    lang: code,
  }));
}

/** The member's choice, where `null` is "Same as device", and how to change it. */
export function useLanguage(): [string | null, (language: string | null) => void] {
  return [useSyncExternalStore(subscribe, chosenLanguage), choose];
}

let made: { key: string; formats: Formats } | undefined;

/** The formats now in force: the same object until the language or a choice changes. */
function currentFormats(): Formats {
  const region = chosenRegion() ?? deviceRegion([...navigator.languages, current.language]);
  const personal = chosenPersonal();
  const key = JSON.stringify([current.language, region, personal]);
  if (made?.key !== key) {
    made = { key, formats: formatsFor(current.language, region, personal) };
  }
  return made.formats;
}

/** The formats of the chosen country, with the personal choices, in the language of the app. */
export function useFormats(): Formats {
  return useSyncExternalStore(subscribe, currentFormats);
}

function text(name: TextName, values?: Record<string, string | number | Date | Day>): Text {
  return formatText(current.texts[name], currentFormats(), values) as Text;
}

/** Gives a text by its name. A hook, so that a change of language or formats redraws its users. */
export function useText(): typeof text {
  useFormats();
  return text;
}
