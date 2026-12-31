import assert from "node:assert/strict";
import { readdirSync } from "node:fs";
import { test } from "node:test";
import {
  deviceRegion,
  deviceTimeZone,
  type Formats,
  formatsFor,
  type Personal,
  personalChoices,
  regions,
  timeZones,
} from "./formats.ts";

// A Monday.
const day = { year: 2026, month: 12, day: 28 };
const moment = new Date(2026, 11, 28, 14, 30);
const written = { weekday: "long", day: "numeric", month: "long" } as const;

/** What these formats show, with every space as an ordinary one. */
function shown(formats: Formats) {
  const plain = (text: string) => text.replace(/\s/g, " ");
  return {
    words: plain(formats.date(day, written)),
    digits: plain(formats.date(day, {})),
    time: plain(formats.time(moment)),
    number: plain(formats.number(1000.5)),
    firstDay: formats.firstDay,
  };
}

test("English with the format of France", () => {
  const formats = formatsFor("en", "FR");
  assert.deepEqual(shown(formats), {
    words: "Monday 28 December",
    digits: "28/12/2026",
    time: "14:30",
    number: "1 000,5",
    firstDay: 1,
  });
  // The space is one at which a line does not break.
  assert.equal(formats.number(1000.5), "1\u00a0000,5");
});

test("English with the format of the United States", () => {
  assert.deepEqual(shown(formatsFor("en", "US")), {
    words: "Monday, December 28",
    digits: "12/28/2026",
    time: "2:30 PM",
    number: "1,000.5",
    firstDay: 7,
  });
});

test("French with the format of the United States keeps French dates in words", () => {
  const found = shown(formatsFor("fr", "US"));
  assert.equal(found.words, "lundi 28 décembre");
  assert.equal(found.digits, "12/28/2026");
  assert.equal(found.number, "1,000.5");
});

test("a country with several languages uses the one of the app", () => {
  const both = (region: string) =>
    ["en", "fr"].map((language) => {
      const { digits, number } = shown(formatsFor(language, region));
      return `${digits} ${number}`;
    });
  assert.deepEqual(both("CA"), ["2026-12-28 1,000.5", "2026-12-28 1 000,5"]);
  // English is not spoken in these two, so it takes the first language: German, and Dutch.
  assert.deepEqual(both("BE"), ["28/12/2026 1.000,5", "28/12/2026 1 000,5"]);
  const [english, french] = both("CH");
  assert.equal(english, "28.12.2026 1'000.5");
  // Versions of Node differ on the thousands of French in Switzerland.
  assert.match(french ?? "", /^28\.12\.2026 1[ ']000,5$/);
});

test("a date in words is written as the app's language writes it in that country", () => {
  assert.equal(
    formatsFor("de", "AT").date({ year: 2026, month: 1, day: 5 }, { month: "long" }),
    "Jänner",
  );
  assert.equal(shown(formatsFor("en", "CA")).words, "Monday, December 28");
  assert.equal(shown(formatsFor("es", "US")).words, "lunes, 28 de diciembre");
  // Latvia writes year, day, month, which counts as day, month, year.
  assert.equal(shown(formatsFor("en", "LV")).words, "Monday 28 December");
});

test("a day's name alone is a word, not a date in digits", () => {
  assert.equal(formatsFor("en", "FR").date(day, { weekday: "long" }), "Monday");
});

test("every country gives dates in digits with two, two and four digits", () => {
  const early = { year: 2026, month: 3, day: 8 };
  for (const region of regions) {
    for (const language of ["en", "fr", "es"]) {
      const digits = formatsFor(language, region).date(early, {});
      const parts = (digits.match(/\d+/g) ?? []).sort();
      assert.deepEqual(parts, ["03", "08", "2026"], `${language} ${region}: ${digits}`);
      // No word of another language, such as the Bulgarian for "year".
      assert.doesNotMatch(digits, /\p{L}/u, `${language} ${region}`);
      assert.equal(digits, digits.trim());
    }
  }
});

test("morning and afternoon are said in the language of the app", () => {
  assert.equal(shown(formatsFor("en", "GR")).time, "2:30 PM");
  assert.equal(shown(formatsFor("en", "MX")).time, "2:30 PM");
  assert.match(shown(formatsFor("el", "GR")).time, /^2:30 μ/);
  // The choice is written as it is named, also where the country's language puts "PM" first.
  for (const region of ["HU", "BG", "LT"]) {
    assert.equal(shown(formatsFor("en", region, { hours: 12 })).time, "2:30 PM", region);
  }
});

test("a personal choice changes its part alone", () => {
  const spain = shown(formatsFor("en", "ES"));
  assert.deepEqual(shown(formatsFor("en", "ES", { firstDay: 7 })), { ...spain, firstDay: 7 });
  assert.deepEqual(shown(formatsFor("en", "ES", { hours: 12 })), { ...spain, time: "2:30 PM" });
  const france = shown(formatsFor("en", "FR"));
  assert.deepEqual(shown(formatsFor("en", "FR", { dates: "mdy" })), {
    ...france,
    words: "Monday, December 28",
    digits: "12/28/2026",
  });
  const states = shown(formatsFor("en", "US"));
  assert.deepEqual(shown(formatsFor("en", "US", { hours: 24 })), { ...states, time: "14:30" });
});

test("the 12-hour clock of a country that has it is written as there", () => {
  for (const region of ["NZ", "AU", "US", "GR"]) {
    for (const language of ["en", "fr"]) {
      const own = formatsFor(language, region).time(moment);
      assert.equal(formatsFor(language, region, { hours: 12 }).time(moment), own, region);
    }
  }
  assert.equal(shown(formatsFor("en", "NZ", { hours: 12 })).time, "2:30 pm");
  assert.equal(shown(formatsFor("en", "NZ", { hours: 24 })).time, "14:30");
});

test("every personal style is written in its own way", () => {
  // The names are kept on devices, so they stay as they are.
  assert.deepEqual(
    personalChoices.dates.map((dates) => [dates, formatsFor("fr", "FR", { dates }).date(day, {})]),
    [
      ["dmy", "28/12/2026"],
      ["mdy", "12/28/2026"],
      ["ymd", "2026-12-28"],
      ["dmy-dots", "28.12.2026"],
    ],
  );
  assert.deepEqual(
    personalChoices.numbers.map((numbers) => [
      numbers,
      shown(formatsFor("en", "US", { numbers })).number,
    ]),
    [
      ["space-comma", "1 000,5"],
      ["comma-point", "1,000.5"],
      ["point-comma", "1.000,5"],
      ["apostrophe-point", "1'000.5"],
    ],
  );
});

test("English of India, Singapore and South Africa puts the day before the month", () => {
  for (const region of ["IN", "SG", "ZA"]) {
    assert.equal(deviceRegion([`en-${region}`]), region);
    assert.match(shown(formatsFor("en", region)).words, /^Monday,? 28 December$/, region);
  }
  assert.equal(shown(formatsFor("en", "IN")).digits, "28/12/2026");
  assert.equal(shown(formatsFor("en", "SG")).digits, "28/12/2026");
  assert.equal(formatsFor("en", "IN").number(1234567), "12,34,567");
});

test("how a date in words is written is worked out once", (context) => {
  const formats = formatsFor("en", "FR", { firstDay: 1 });
  formats.date(day, written);
  // What looks for the order of day, month and year.
  const looked = context.mock.method(Intl.DateTimeFormat.prototype, "formatToParts");
  formats.date(day, written);
  formatsFor("en", "FR").date(day, written);
  assert.equal(looked.mock.callCount(), 0);
});

test("the device's country", () => {
  assert.equal(deviceRegion(["fr-CA"]), "CA");
  assert.equal(deviceRegion(["fr"]), "FR");
  assert.equal(deviceRegion(["en"]), "US");
  assert.equal(deviceRegion(["ja-XX", "de-AT"]), "AT");
  // The caller puts the app's language last, for a browser that names no country known here.
  assert.equal(deviceRegion(["ja-XX", "en"]), "US");
  // Some browsers on Linux give such a name, which is not a language tag.
  assert.equal(deviceRegion(["en-US@posix", "fr-BE"]), "BE");
  assert.equal(deviceRegion([]), "US");
});

test("formats already made follow the time zone of the device", () => {
  const before = process.env.TZ;
  try {
    const formats = formatsFor("en", "GB");
    const summer = new Date(Date.UTC(2026, 6, 1, 23, 30));
    const winter = new Date(Date.UTC(2026, 0, 1, 12));
    const seen = () => [formats.time(summer), formats.time(winter)];
    process.env.TZ = "Europe/London";
    assert.deepEqual(seen(), ["0:30", "12:00"]);
    // In winter, London and Reykjavik have the same time, and in summer they do not.
    process.env.TZ = "Atlantic/Reykjavik";
    assert.deepEqual(seen(), ["23:30", "12:00"]);
    process.env.TZ = "Asia/Kolkata";
    assert.deepEqual(seen(), ["5:00", "17:30"]);
  } finally {
    if (before === undefined) {
      delete process.env.TZ;
    } else {
      process.env.TZ = before;
    }
  }
});

test("the form of a date takes no time and no time zone", () => {
  const formats = formatsFor("en", "FR");
  // Never called: the type check fails if one of these forms is accepted.
  const _refused = () => [
    // @ts-expect-error
    formats.date(day, { hour: "numeric" }),
    // @ts-expect-error
    formats.date(day, { minute: "2-digit" }),
    // @ts-expect-error
    formats.date(day, { second: "2-digit" }),
    // @ts-expect-error
    formats.date(day, { fractionalSecondDigits: 1 }),
    // @ts-expect-error
    formats.date(day, { dayPeriod: "short" }),
    // @ts-expect-error
    formats.date(day, { timeStyle: "short" }),
    // @ts-expect-error
    formats.date(day, { hour12: true }),
    // @ts-expect-error
    formats.date(day, { hourCycle: "h23" }),
    // @ts-expect-error
    formats.date(day, { timeZone: "UTC" }),
    // @ts-expect-error
    formats.date(day, { timeZoneName: "short" }),
  ];
});

test("dates chosen with the year first keep the country's order in words", () => {
  const dates = "ymd";
  for (const region of ["US", "HU", "SE", "FR"]) {
    const chosen = shown(formatsFor("en", region, { dates }));
    assert.equal(chosen.words, shown(formatsFor("en", region)).words, region);
    assert.equal(chosen.digits, "2026-12-28", region);
  }
});

test("a language that the country does not speak is written as it is", () => {
  const form = { weekday: "short", day: "numeric", month: "short", year: "numeric" } as const;
  for (const region of ["FR", "DE"]) {
    assert.equal(formatsFor("es", region).date(day, form), "lun, 28 dic 2026", region);
  }
  // Where it is spoken, the country's own.
  assert.equal(formatsFor("es", "US").date(day, form), "lun, 28 de dic de 2026");
});

test("a date in digits shows the parts that were asked for", () => {
  const early = { year: 2026, month: 3, day: 8 };
  const formats = formatsFor("en", "FR");
  assert.equal(formats.date(early, { day: "numeric" }), "8");
  assert.equal(formats.date(early, { year: "numeric" }), "2026");
  assert.equal(formats.date(early, { year: "numeric", month: "numeric" }), "03/2026");
  assert.equal(formats.date(early, { day: "numeric", month: "numeric" }), "08/03");
  assert.equal(formatsFor("en", "US").date(early, { day: "numeric", month: "numeric" }), "03/08");
  assert.equal(formats.date(early, { dateStyle: "short" }), "08/03/2026");
});

test("no part of a date in digits brings a word of another language", () => {
  const forms = [
    { day: "numeric" },
    { year: "numeric" },
    { year: "numeric", month: "numeric" },
    { day: "numeric", month: "numeric" },
  ] as const;
  for (const region of regions) {
    for (const form of forms) {
      const found = formatsFor("en", region).date(day, form);
      assert.match(found, /^\d[\d./ -]*$/, `${region} ${JSON.stringify(form)}: ${found}`);
      assert.equal(found, found.trim(), region);
    }
  }
});

test("a country that is not known is replaced by the language's own", () => {
  for (const region of ["XX", "", "toString", "not a country"]) {
    assert.deepEqual(shown(formatsFor("fr", region)), shown(formatsFor("fr", "FR")), region);
  }
  // The language names no country that is known either. No country has the code XX.
  assert.deepEqual(shown(formatsFor("ja-XX", "XX")), shown(formatsFor("ja-XX", "US")));
});

test("the languages of minorities that a country writes in", () => {
  // Each writes its own way there, not as the country's first language does.
  for (const [language, region] of [
    ["de", "IT"],
    ["hu", "RO"],
    ["hu", "SK"],
  ] as const) {
    const own = new Intl.NumberFormat(`${language}-${region}`).format(1000.5);
    assert.equal(formatsFor(language, region).number(1000.5), own, `${language}-${region}`);
  }
});

// Narrow spaces are not in the typeface file that every device has. The browser would ask the
// server for another one, which would tell the server about the country.
test("no country writes with a narrow space", () => {
  const personal: Personal[] = [
    {},
    ...personalChoices.dates.map((dates) => ({ dates })),
    ...personalChoices.numbers.map((numbers) => ({ numbers })),
    ...personalChoices.hours.map((hours) => ({ hours })),
  ];
  const found = new Set<string>();
  // Every language of the app, also one that was added later.
  const languages = readdirSync(new URL("./languages/", import.meta.url)).map((file) =>
    file.slice(0, -".json".length),
  );
  assert.ok(languages.length >= 2);
  for (const language of languages) {
    for (const region of regions) {
      for (const choices of personal) {
        const formats = formatsFor(language, region, choices);
        const shown = [
          formats.number(-1234567.5),
          formats.number(0.5, { style: "percent" }),
          formats.date(day, written),
          formats.date(day, {}),
          formats.date(day, { month: "long", year: "numeric" }),
          formats.time(moment),
          formats.time(new Date(2026, 11, 28, 0, 5)),
        ].join("");
        if (/[\u202f\u2009]/.test(shown)) {
          found.add(`${language}-${region}`);
        }
      }
    }
  }
  assert.deepEqual([...found], []);
});

test("the time zone of the device is among those to choose from, whatever it is called", () => {
  const before = process.env.TZ;
  try {
    for (const zone of ["Europe/Paris", "America/Argentina/Buenos_Aires", "Asia/Calcutta", "UTC"]) {
      process.env.TZ = zone;
      const own = deviceTimeZone();
      assert.match(own, /^[\w/+-]{1,64}$/);
      const zones = timeZones();
      assert.ok(zones.includes(own), own);
      assert.equal(new Set(zones).size, zones.length);
      assert.deepEqual(zones, zones.toSorted());
    }
    assert.ok(timeZones().length > 300);
  } finally {
    if (before === undefined) {
      delete process.env.TZ;
    } else {
      process.env.TZ = before;
    }
  }
});
