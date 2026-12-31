// Dates, times, numbers and weeks as people of a country write them, in the language of the app.
// Nothing else calls `Intl` for what people read. Node runs it as it is, for the checks of the
// texts.
import type { Day } from "./day.ts";
import table from "./regions.json" with { type: "json" };

type Country = {
  /** The languages spoken there that browsers can format, the most used first. */
  languages: string[];
  /** From 1 for Monday to 7 for Sunday. Here because not every browser can tell. */
  firstDay: number;
  /** For a country with no such language: a locale that writes as it does. */
  writesLike?: string;
};

const countries: Record<string, Country> = table;

export const regions: readonly string[] = Object.keys(countries);

type Order = "dmy" | "mdy" | "ymd";

// Each personal style is written as this locale writes. The names are kept on the devices, so they
// never change. `words` is the order that a style asks of a date in words. A year first asks none:
// the country's stays.
const dateStyles = {
  dmy: { locale: "en-GB", words: "dmy" },
  mdy: { locale: "en-US", words: "mdy" },
  ymd: { locale: "sv-SE", words: undefined },
  "dmy-dots": { locale: "de-DE", words: "dmy" },
} as const;
const numberStyles = {
  "space-comma": "fr-FR",
  "comma-point": "en-US",
  "point-comma": "de-DE",
  "apostrophe-point": "de-CH",
} as const;
// A chosen clock is written as American English writes it, except the 12-hour clock in a country
// that has it already, which writes it its own way.
const clock = { locale: "en-US", 12: "h12", 24: "h23" } as const;

export type DateStyle = keyof typeof dateStyles;
export type NumberStyle = keyof typeof numberStyles;

/** What a person chose instead of the habits of the country. */
export type Personal = {
  firstDay?: 1 | 6 | 7;
  dates?: DateStyle;
  hours?: 12 | 24;
  numbers?: NumberStyle;
};

/** What each part can be changed to, in the order that it is offered. */
export const personalChoices = {
  firstDay: [1, 6, 7],
  dates: Object.keys(dateStyles) as DateStyle[],
  hours: [24, 12],
  numbers: Object.keys(numberStyles) as NumberStyle[],
} as const satisfies { [Part in keyof Personal]-?: readonly NonNullable<Personal[Part]>[] };

declare const fromFormats: unique symbol;

/**
 * A date, a time or a number as it is written, or a day's name. It is no text to translate, so
 * people may read it as it is.
 */
export type Formatted = string & { readonly [fromFormats]: true };

/** How a date is written. It has no time, and no time zone: a day is the same in all of them. */
type DateForm = Omit<
  Intl.DateTimeFormatOptions,
  | "hour"
  | "minute"
  | "second"
  | "fractionalSecondDigits"
  | "dayPeriod"
  | "timeStyle"
  | "hour12"
  | "hourCycle"
  | "timeZone"
  | "timeZoneName"
>;

export type Formats = {
  /** The language of the app, which the words are in. */
  language: string;
  /** The country in use: the one asked for, or the one that replaced it. */
  region: string;
  number(value: number | bigint, options?: Intl.NumberFormatOptions): Formatted;
  /** A written-out date if `form` has the month or only the day's name in words, else digits. */
  date(day: Day, form: DateForm): Formatted;
  time(moment: Date | number): Formatted;
  /** From 1 for Monday to 7 for Sunday. */
  firstDay: number;
};

// Making an `Intl` object is slow, and so is asking one for the order of a date.
const made = new Map<string, unknown>();

function kept<T>(key: unknown[], make: () => T): T {
  const name = JSON.stringify(key);
  let found = made.get(name) as T | undefined;
  if (found === undefined) {
    found = make();
    made.set(name, found);
  }
  return found;
}

// A format holds on to the time zone that it was made in, and a phone travels. So every one that
// writes is in UTC: it is given a day as its start there, and a time as its `wallClock`.
function dateFormat(locale: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  return kept(
    ["date", locale, options],
    () => new Intl.DateTimeFormat(locale, { ...options, timeZone: "UTC" }),
  );
}

/** The moment at which this day starts in UTC. */
function startInUtc({ year, month, day }: Day): number {
  // Not `Date.UTC`, which takes a year before 100 as one of the 20th century.
  return new Date(0).setUTCFullYear(year, month - 1, day);
}

/** The moment whose date and time in UTC are those that the device shows for this one. */
function wallClock(moment: Date | number): number {
  const at = new Date(moment);
  return Date.UTC(
    at.getFullYear(),
    at.getMonth(),
    at.getDate(),
    at.getHours(),
    at.getMinutes(),
    at.getSeconds(),
  );
}

/** The time zone of this device, as the shared rules take it. */
export function deviceTimeZone(): string {
  return new Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
}

/** The time zones to choose from. A browser may call its own by an older name, or list none. */
export function timeZones(): string[] {
  const known = Intl.supportedValuesOf?.("timeZone") ?? [];
  return [...new Set([...known, deviceTimeZone(), "UTC"])].sort();
}

/** What finds the date in a time zone, or `null` for a zone that the device does not know. */
function zoneFormat(zone: string): Intl.DateTimeFormat | null {
  return kept(["zone", zone], () => {
    try {
      // Read by the program, so always in the same digits and calendar.
      return new Intl.DateTimeFormat("en-US-u-ca-gregory-nu-latn", {
        timeZone: zone,
        year: "numeric",
        month: "numeric",
        day: "numeric",
      });
    } catch (error) {
      if (error instanceof RangeError) {
        return null;
      }
      throw error;
    }
  });
}

/** The date that it is in this time zone, or `undefined` for a zone that the device does not know. */
export function dateIn(zone: string, moment: Date): Day | undefined {
  const parts = zoneFormat(zone)?.formatToParts(moment);
  const number = (part: keyof Day) => Number(parts?.find(({ type }) => type === part)?.value);
  return parts && { year: number("year"), month: number("month"), day: number("day") };
}

function languageOf(locale: string): string {
  return new Intl.Locale(locale).language;
}

/** The language as that country has it: `fr` in Canada is `fr-CA`. */
function inRegion(language: string, region: string): string {
  return new Intl.Locale(language, { region }).toString();
}

/** The order of day, month and year in a long date. */
function orderOf(locale: string): Order {
  const order = dateFormat(locale, { day: "numeric", month: "long", year: "numeric" })
    .formatToParts(0)
    .filter(({ type }) => type === "day" || type === "month" || type === "year")
    .map(({ type }) => type[0])
    .join("");
  // A few countries give a strange one, such as year, day, month.
  return order === "mdy" || order === "ymd" ? order : "dmy";
}

/** The variant of the app's language that writes a date in words in this order, if there is one. */
function wordsLocale(language: string, region: string, order: Order): string {
  const spoken = countries[region]?.languages.includes(languageOf(language));
  // The country's own variant first, then the language as it is. Then the two where English, the
  // language with more than one order, is written most, and then any other.
  const found = [
    ...(spoken ? [inRegion(language, region)] : []),
    language,
    ...["US", "GB", ...regions].map((place) => inRegion(language, place)),
  ].find((locale) => orderOf(locale) === order);
  return found ?? language;
}

/**
 * The text of a date in digits or of a time. The locale may be of another language than the app's,
 * so its words are replaced: "PM" is said in the app's language, and a word such as the Bulgarian
 * one for "year", or the Japanese sign for it, is left out.
 */
function inLanguage(format: Intl.DateTimeFormat, moment: Date | number, language: string): string {
  const parts = format.formatToParts(moment);
  if (languageOf(format.resolvedOptions().locale) === languageOf(language)) {
    return parts.map(({ value }) => value).join("");
  }
  return parts
    .map(({ type, value }) => {
      if (type === "dayPeriod") {
        return dateFormat(language, { hour: "numeric", hourCycle: "h12" })
          .formatToParts(moment)
          .find((part) => part.type === "dayPeriod")?.value;
      }
      return type === "literal" ? value.replace(/\s*\p{L}+(\.|$)/gu, "") : value;
    })
    .join("");
}

/**
 * With an ordinary space that does not break in place of a narrow one, which France writes between
 * thousands, and French before some punctuation. The typeface file that every device has lacks the
 * narrow one, so the browser would ask the server for another file, which would tell it about the
 * country.
 */
export function wideSpaces(text: string): string {
  return text.replaceAll("\u202f", "\u00a0");
}

/**
 * The formats of a country, with the choices of a person. A country that is not known here, such as
 * one kept by another version, is replaced by the language's own, or by the United States.
 */
export function formatsFor(language: string, wanted: string, personal: Personal = {}): Formats {
  const region = Object.hasOwn(countries, wanted) ? wanted : deviceRegion([language]);
  const country = countries[region] as Country;
  const spoken = country.languages.includes(languageOf(language));
  // A locale that exists, for what is written in digits.
  const locale =
    country.writesLike ?? inRegion(spoken ? language : (country.languages[0] as string), region);
  const numberLocale = personal.numbers ? numberStyles[personal.numbers] : locale;
  const dateStyle = personal.dates ? dateStyles[personal.dates] : undefined;
  const dateLocale = dateStyle?.locale ?? locale;
  const countryCycle = dateFormat(locale, { hour: "numeric" }).resolvedOptions().hourCycle;
  const twelve = countryCycle === "h11" || countryCycle === "h12";
  // The clock to write instead of the country's, if one that it has not was chosen.
  const otherClock = personal.hours === 12 && twelve ? undefined : personal.hours;
  const timeLocale = otherClock ? clock.locale : locale;
  const hourCycle = otherClock ? clock[otherClock] : countryCycle;

  // As `Intl` writes, before the narrow spaces are replaced.
  const formats = {
    number: (value: number | bigint, options: Intl.NumberFormatOptions = {}) =>
      kept(
        ["number", numberLocale, options],
        () => new Intl.NumberFormat(numberLocale, options),
      ).format(value),
    date(day: Day, form: DateForm) {
      const start = startInUtc(day);
      const inWords =
        form.dateStyle !== undefined
          ? form.dateStyle !== "short"
          : form.month === undefined
            ? form.weekday !== undefined
            : form.month !== "numeric" && form.month !== "2-digit";
      if (inWords) {
        const words = kept(["words", language, region, dateStyle?.words], () =>
          wordsLocale(language, region, dateStyle?.words ?? orderOf(locale)),
        );
        return dateFormat(words, form).format(start);
      }
      // The parts that the form names, or else the whole date.
      const named = form.day ?? form.month ?? form.year;
      const shows = (part: "day" | "month" | "year") => !named || form[part] !== undefined;
      const padded = shows("day") && shows("month") ? "2-digit" : "numeric";
      const digits = dateFormat(dateLocale, {
        day: shows("day") ? padded : undefined,
        month: shows("month") ? padded : undefined,
        year: shows("year") ? "numeric" : undefined,
      });
      return inLanguage(digits, start, language);
    },
    time: (moment: Date | number) =>
      inLanguage(
        dateFormat(timeLocale, { hour: "numeric", minute: "2-digit", hourCycle }),
        wallClock(moment),
        language,
      ),
  };
  const written = (text: string) => wideSpaces(text) as Formatted;
  return {
    language,
    region,
    number: (value, options) => written(formats.number(value, options)),
    date: (day, form) => written(formats.date(day, form)),
    time: (moment) => written(formats.time(moment)),
    firstDay: personal.firstDay ?? country.firstDay,
  };
}

/**
 * The first country that the browser's languages name and that is known here. A language without a
 * country stands for its main one. Put the app's language last, for when they name none.
 */
export function deviceRegion(languages: readonly string[]): string {
  for (const name of languages) {
    let locale: Intl.Locale;
    try {
      locale = new Intl.Locale(name);
    } catch {
      // Not a language tag.
      continue;
    }
    const region = locale.region ?? locale.maximize().region;
    if (region !== undefined && region in countries) {
      return region;
    }
  }
  return "US";
}
