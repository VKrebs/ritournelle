// The names of languages and countries, which the browser has, so that no file translates them,
// and the order in which a language lists them.
import type { Text } from "./language";

/** A language in its own words, such as "Français", starting with a capital. */
export function languageName(language: string): Text {
  const name = new Intl.DisplayNames([language], { type: "language" }).of(language) ?? language;
  const [first = "", ...rest] = name;
  return (first.toLocaleUpperCase(language) + rest.join("")) as Text;
}

/** These countries, named and sorted as the language does. */
export function countriesByName(
  regions: readonly string[],
  language: string,
): { region: string; name: Text }[] {
  const names = new Intl.DisplayNames([language], { type: "region" });
  const collator = new Intl.Collator(language);
  return regions
    .map((region) => ({ region, name: (names.of(region) ?? region) as Text }))
    .sort((a, b) => collator.compare(a.name, b.name));
}

/** These languages, each by its own name, sorted as the language of the app does. */
export function languagesByName(
  languages: readonly string[],
  language: string,
): { code: string; name: Text }[] {
  const collator = new Intl.Collator(language);
  return languages
    .map((code) => ({ code, name: languageName(code) }))
    .sort((a, b) => collator.compare(a.name, b.name));
}
