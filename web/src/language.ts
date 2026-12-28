// The language of the app: which one, and the texts in it.
import { formatText } from "./format";
import { deviceRegion, formatsFor } from "./formats";
import english from "./languages/en.json";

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

let current: { language: string; texts: Texts } = { language: "en", texts: english };
let formats = formatsFor("en", "US");

/** The first language of the browser that the app has: `fr` also serves `fr-CA`. */
function preferredLanguage(): string {
  for (const wanted of navigator.languages) {
    const found = [wanted, wanted.split("-")[0]].find(
      (name) => name !== undefined && languages.includes(name),
    );
    if (found !== undefined) {
      return found;
    }
  }
  return "en";
}

/** Loads the texts, and says on the page which language they are in. Call it before drawing. */
export async function startLanguage(): Promise<void> {
  const language = preferredLanguage();
  const load = others[language];
  if (load !== undefined) {
    try {
      current = { language, texts: await load() };
    } catch (error) {
      // An app in English is better than an empty page.
      console.error(error);
    }
  }
  document.documentElement.lang = current.language;
  const region = deviceRegion([...navigator.languages, current.language]);
  formats = formatsFor(current.language, region);
}

function text(name: TextName, values?: Record<string, string | number | Date>): Text {
  return formatText(current.texts[name], formats, values) as Text;
}

/** Gives a text by its name. A hook, so that a change of language can later redraw its users. */
export function useText(): typeof text {
  return text;
}
