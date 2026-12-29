// How a text of a language file is read. The app and the checks of the texts both use this, so that
// they cannot disagree. Nothing here depends on Vite, so that Node runs it as it is.
import { type Formatters, IntlMessageFormat } from "intl-messageformat";
import type { Day } from "./day.ts";
import { type Formats, wideSpaces } from "./formats.ts";

/** Reads a text in the ICU message format, and stops with an error if it cannot. */
export function readMessage(
  message: string,
  language: string,
  formatters?: Formatters,
): IntlMessageFormat {
  // A text holds no markup, so `<` is a plain character.
  return new IntlMessageFormat(message, language, undefined, { ignoreTag: true, formatters });
}

const pluralRules = new Map<string, Intl.PluralRules>();

/** Plurals follow the language; the numbers, dates and times in a text follow the country. */
function formattersFor(formats: Formats): Formatters {
  return {
    // The library only calls `format`.
    getNumberFormat: (_, options) =>
      ({
        format: (value: number): string =>
          formats.number(value, options as Intl.NumberFormatOptions),
      }) as Intl.NumberFormat,
    getDateTimeFormat: (_, options) => {
      // A form of `{…, time}` asks for an hour; a date, also one without a form, does not.
      const clock = options?.hour !== undefined && options.day === undefined;
      return {
        // A moment for a time, and a day for a date. The checks read only the texts, so nothing
        // refuses the wrong one of the two before it gets here, where it throws.
        format: (value: number | Date | Day): string =>
          clock ? formats.time(value as number | Date) : formats.date(value as Day, options ?? {}),
      } as Intl.DateTimeFormat;
    },
    getPluralRules: (locales, options) => {
      const key = `${locales} ${options?.type}`;
      const rules = pluralRules.get(key) ?? new Intl.PluralRules(locales, options);
      pluralRules.set(key, rules);
      return rules;
    },
  };
}

export function formatText(
  message: string,
  formats: Formats,
  values?: Record<string, string | number | Date | Day>,
): string {
  const read = readMessage(message, formats.language, formattersFor(formats));
  // Only an object put into a text as it is, as `{day}`, would give anything but one string.
  return wideSpaces(String(read.format(values)));
}
