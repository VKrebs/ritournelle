import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { deviceRegion, type Formats, formatsFor, type Personal, regions } from "./formats.ts";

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

test("formats already made follow the time zone of the device", () => {
  const before = process.env.TZ;
  try {
    const formats = formatsFor("en", "GB");
    const summer = new Date(Date.UTC(2026, 6, 1, 23, 30));
    const winter = new Date(Date.UTC(2026, 0, 1, 12));
    const seen = () => [
      formats.date(summer, written),
      formats.date(summer, {}),
      formats.time(summer),
      formats.time(winter),
    ];
    process.env.TZ = "Europe/London";
    assert.deepEqual(seen(), ["Thursday 2 July", "02/07/2026", "0:30", "12:00"]);
    // In winter, London and Reykjavik have the same time, and in summer they do not.
    process.env.TZ = "Atlantic/Reykjavik";
    assert.deepEqual(seen(), ["Wednesday 1 July", "01/07/2026", "23:30", "12:00"]);
    process.env.TZ = "Asia/Kolkata";
    assert.deepEqual(seen(), ["Thursday 2 July", "02/07/2026", "5:00", "17:30"]);
    // A form that asks for the zone's name gets the device's, not the one that formats are kept in.
    const named = formats.date(summer, { month: "long", timeZoneName: "short" });
    assert.match(named, /GMT\+5:30/);
  } finally {
    if (before === undefined) {
      delete process.env.TZ;
    } else {
      process.env.TZ = before;
    }
  }
});

test("dates chosen with the year first keep the country's order in words", () => {
  const dates = "2026-12-28";
  for (const region of ["US", "HU", "SE", "FR"]) {
    const chosen = shown(formatsFor("en", region, { dates }));
    assert.equal(chosen.words, shown(formatsFor("en", region)).words, region);
    assert.equal(chosen.digits, dates, region);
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
  const early = new Date(2026, 2, 8);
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
  for (const region of ["JP", "", "toString", "not a country"]) {
    assert.deepEqual(shown(formatsFor("fr", region)), shown(formatsFor("fr", "FR")), region);
  }
  assert.deepEqual(shown(formatsFor("ja", "JP")), shown(formatsFor("ja", "US")));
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

/** The characters of the typeface file that every device has: the one for plain Latin. */
function plainLatin(): (character: string) => boolean {
  const styles = readFileSync(
    new URL("../node_modules/@fontsource-variable/inter/wght.css", import.meta.url),
    "utf8",
  );
  const list = /inter-latin-wght-normal[^}]*unicode-range:([^;]*);/.exec(styles)?.[1] ?? "";
  const ranges = list.split(",").map((range) => {
    const [first = "", last = first] = range.trim().slice("U+".length).split("-");
    return [Number.parseInt(first, 16), Number.parseInt(last, 16)] as const;
  });
  return (character) => {
    const code = character.codePointAt(0) ?? 0;
    return ranges.some(([first, last]) => code >= first && code <= last);
  };
}

// Another character makes the browser ask the server for the file of a typeface that has it, and
// that would tell the server about the country.
test("no country writes with a character that needs another typeface file", () => {
  const has = plainLatin();
  const personal: Personal[] = [
    {},
    ...(["28/12/2026", "12/28/2026", "2026-12-28", "28.12.2026"] as const).map((dates) => ({
      dates,
    })),
    ...(["1 000,5", "1,000.5", "1.000,5", "1'000.5"] as const).map((numbers) => ({ numbers })),
    { hours: 12 },
    { hours: 24 },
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
          formats.time(day),
          formats.time(new Date(2026, 11, 28, 0, 5)),
        ].join("");
        for (const character of shown) {
          if (!has(character)) {
            found.add(`U+${character.codePointAt(0)?.toString(16)} ${language}-${region}`);
          }
        }
      }
    }
  }
  assert.deepEqual([...found], []);
});
