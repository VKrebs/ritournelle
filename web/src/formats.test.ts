import assert from "node:assert/strict";
import { test } from "node:test";
import { deviceRegion, type Formats, formatsFor, regions } from "./formats.ts";

// A Monday.
const day = new Date(2026, 11, 28, 14, 30);
const written = { weekday: "long", day: "numeric", month: "long" } as const;

/** What these formats show, with every space as an ordinary one. */
function shown(formats: Formats) {
  const plain = (text: string) => text.replace(/\s/g, " ");
  return {
    words: plain(formats.date(day, written)),
    digits: plain(formats.date(day, {})),
    time: plain(formats.time(day)),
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
  assert.equal(formats.number(1000.5), "1\u202f000,5");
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
  assert.equal(formatsFor("de", "AT").date(new Date(2026, 0, 5), { month: "long" }), "Jänner");
  assert.equal(shown(formatsFor("en", "CA")).words, "Monday, December 28");
  assert.equal(shown(formatsFor("es", "US")).words, "lunes, 28 de diciembre");
  // Latvia writes year, day, month, which counts as day, month, year.
  assert.equal(shown(formatsFor("en", "LV")).words, "Monday 28 December");
});

test("a day's name alone is a word, not a date in digits", () => {
  assert.equal(formatsFor("en", "FR").date(day, { weekday: "long" }), "Monday");
});

test("every country gives dates in digits with two, two and four digits", () => {
  const early = new Date(2026, 2, 8);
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
  assert.deepEqual(shown(formatsFor("en", "FR", { dates: "12/28/2026" })), {
    ...france,
    words: "Monday, December 28",
    digits: "12/28/2026",
  });
  const states = shown(formatsFor("en", "US"));
  assert.deepEqual(shown(formatsFor("en", "US", { hours: 24 })), { ...states, time: "14:30" });
});

test("every personal style writes what it is named after", () => {
  for (const dates of ["28/12/2026", "12/28/2026", "2026-12-28", "28.12.2026"] as const) {
    assert.equal(formatsFor("fr", "FR", { dates }).date(day, {}), dates);
  }
  for (const numbers of ["1 000,5", "1,000.5", "1.000,5", "1'000.5"] as const) {
    assert.equal(shown(formatsFor("en", "US", { numbers })).number, numbers);
  }
});

test("the device's country", () => {
  assert.equal(deviceRegion(["fr-CA"]), "CA");
  assert.equal(deviceRegion(["fr"]), "FR");
  assert.equal(deviceRegion(["en"]), "US");
  assert.equal(deviceRegion(["ja-JP", "de-AT"]), "AT");
  // The caller puts the app's language last, for a browser that names no country known here.
  assert.equal(deviceRegion(["ja-JP", "en"]), "US");
  // Some browsers on Linux give such a name, which is not a language tag.
  assert.equal(deviceRegion(["en-US@posix", "fr-BE"]), "BE");
  assert.equal(deviceRegion([]), "US");
});
