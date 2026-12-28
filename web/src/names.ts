// The names of languages and countries, which the browser has, so that no file translates them,
// the order in which a language lists them, and the capital of a name that stands alone.
import type { Text } from "./language";

/** A language in its own words, such as "Français", starting with a capital. */
export function languageName(language: string): Text {
  const name = new Intl.DisplayNames([language], { type: "language" }).of(language) ?? language;
  return capitalised(name, language) as Text;
}

/** A name as it is written when it stands alone, by the rules of its language: "Lundi". */
export function capitalised<Name extends string>(name: Name, language: string): Name {
  const [first = "", ...rest] = name;
  return (first.toLocaleUpperCase(language) + rest.join("")) as Name;
}

function regionNames(language: string): (region: string) => Text {
  const names = new Intl.DisplayNames([language], { type: "region" });
  return (region) => (names.of(region) ?? region) as Text;
}

/** A country, named in this language. */
export function countryName(region: string, language: string): Text {
  return regionNames(language)(region);
}

/** These countries, named and sorted as the language does. */
export function countriesByName(
  regions: readonly string[],
  language: string,
): { region: string; name: Text }[] {
  const name = regionNames(language);
  const collator = new Intl.Collator(language);
  return regions
    .map((region) => ({ region, name: name(region) }))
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
