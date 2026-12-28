// Dates, times, numbers and weeks as people of a country write them, in the language of the app.
// Nothing else calls `Intl` for what people read. Node runs it as it is, for the checks of the
// texts.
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

// Each personal style is named after what it shows, and is written as this locale writes.
const dateStyles = {
  "28/12/2026": "en-GB",
  "12/28/2026": "en-US",
  "2026-12-28": "sv-SE",
  "28.12.2026": "de-DE",
} as const;
const numberStyles = {
  "1 000,5": "fr-FR",
  "1,000.5": "en-US",
  "1.000,5": "de-DE",
  "1'000.5": "de-CH",
} as const;
// A chosen clock is written as American English writes it, in every country.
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

export type Formats = {
  /** The language of the app, which the words are in. */
  language: string;
  number(value: number | bigint, options?: Intl.NumberFormatOptions): string;
  /** A written-out date if `form` has the month or only the day's name in words, else digits. */
  date(day: Date | number, form: Intl.DateTimeFormatOptions): string;
  time(moment: Date | number): string;
  /** From 1 for Monday to 7 for Sunday. */
  firstDay: number;
};

type Order = "dmy" | "mdy" | "ymd";

// Making an `Intl` object is slow.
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

function dateFormat(locale: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  return kept(["date", locale, options], () => new Intl.DateTimeFormat(locale, options));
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
  // The country's own variant first. Then the two where English, the language with more than one
  // order, is written most, and then any other.
  const places = [...(spoken ? [region] : []), "US", "GB", ...regions];
  const found = places
    .map((place) => inRegion(language, place))
    .find((locale) => orderOf(locale) === order);
  return found ?? language;
}

/**
 * The text of a date in digits or of a time. The locale may be of another language than the app's,
 * so its words are replaced: "PM" is said in the app's language, and a word such as the Bulgarian
 * one for "year" is left out.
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
      return type === "literal" ? value.replace(/\s*\p{L}+\./gu, "") : value;
    })
    .join("");
}

export function formatsFor(language: string, region: string, personal: Personal = {}): Formats {
  const country = countries[region] as Country;
  const spoken = country.languages.includes(languageOf(language));
  // A locale that exists, for what is written in digits.
  const locale =
    country.writesLike ?? inRegion(spoken ? language : (country.languages[0] as string), region);
  const numberLocale = personal.numbers ? numberStyles[personal.numbers] : locale;
  const dateLocale = personal.dates ? dateStyles[personal.dates] : locale;
  const timeLocale = personal.hours ? clock.locale : locale;
  const hourCycle = personal.hours
    ? clock[personal.hours]
    : dateFormat(locale, { hour: "numeric" }).resolvedOptions().hourCycle;

  return {
    language,
    number: (value, options = {}) =>
      kept(
        ["number", numberLocale, options],
        () => new Intl.NumberFormat(numberLocale, options),
      ).format(value),
    date(day, form) {
      const inWords =
        form.dateStyle !== undefined
          ? form.dateStyle !== "short"
          : form.month === undefined
            ? form.weekday !== undefined
            : form.month !== "numeric" && form.month !== "2-digit";
      if (inWords) {
        return dateFormat(wordsLocale(language, region, orderOf(dateLocale)), form).format(day);
      }
      const digits = dateFormat(dateLocale, { day: "2-digit", month: "2-digit", year: "numeric" });
      return inLanguage(digits, day, language);
    },
    time: (moment) =>
      inLanguage(
        dateFormat(timeLocale, { hour: "numeric", minute: "2-digit", hourCycle }),
        moment,
        language,
      ),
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
