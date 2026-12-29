import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { currentDay, dayAt } from "./day.ts";
import { formatText } from "./format.ts";
import { formatsFor } from "./formats.ts";

const before = process.env.TZ;

afterEach(() => {
  if (before === undefined) {
    delete process.env.TZ;
  } else {
    process.env.TZ = before;
  }
});

const monday = { year: 2026, month: 12, day: 28 };

test("the household's day is the same for a member abroad", () => {
  const moment = new Date("2027-01-01T00:30:00+01:00");
  // Wherever the member is, the day is that of the zone that is asked for.
  for (const device of ["Europe/Paris", "America/Montreal", "Asia/Tokyo"]) {
    process.env.TZ = device;
    assert.deepEqual(dayAt(moment, "Europe/Paris"), { year: 2027, month: 1, day: 1 }, device);
    assert.deepEqual(dayAt(moment, "America/Montreal"), { year: 2026, month: 12, day: 31 }, device);
  }
  // Without a zone, the device's.
  process.env.TZ = "America/Montreal";
  assert.deepEqual(dayAt(moment), { year: 2026, month: 12, day: 31 });
});

test("a day is written the same wherever the device is", () => {
  const formats = formatsFor("en", "FR");
  for (const device of [
    "Pacific/Honolulu",
    "America/New_York",
    "Europe/Paris",
    "Asia/Tokyo",
    "Pacific/Kiritimati",
  ]) {
    process.env.TZ = device;
    const words = formats.date(monday, { weekday: "long", day: "numeric", month: "long" });
    assert.equal(words, "Monday 28 December", device);
    assert.equal(formats.date(monday, {}), "28/12/2026", device);
  }
});

test("days on which the clocks change", () => {
  for (const [date, start, end] of [
    ["2026-03-29", "+01:00", "+02:00"],
    ["2026-10-25", "+02:00", "+01:00"],
  ] as const) {
    const [year, month, day] = date.split("-").map(Number);
    for (const moment of [`${date}T00:00:00${start}`, `${date}T23:59:59${end}`]) {
      process.env.TZ = "Asia/Tokyo";
      assert.deepEqual(dayAt(new Date(moment), "Europe/Paris"), { year, month, day }, moment);
      process.env.TZ = "Europe/Paris";
      assert.deepEqual(dayAt(new Date(moment)), { year, month, day }, moment);
    }
  }
});

test("a zone that the device does not know gives the device's day", () => {
  process.env.TZ = "Pacific/Kiritimati";
  const moment = new Date("2026-12-28T12:00:00Z");
  // Asked twice: the second time, the zone is already known to be unknown.
  for (const zone of ["Mars/Olympus", "Mars/Olympus", ""]) {
    assert.deepEqual(dayAt(moment, zone), { year: 2026, month: 12, day: 29 }, zone);
  }
});

test("a day in a text", () => {
  const formats = formatsFor("en", "FR");
  const written = "{day, date, ::EEEEdMMMM}";
  assert.equal(formatText(written, formats, { day: monday }), "Monday 28 December");
  assert.equal(formatText("{day, date, short}", formats, { day: monday }), "28/12/2026");
});

test("the day of a zone is the same object until it changes there", (context) => {
  process.env.TZ = "Europe/Paris";
  const zone = "America/Montreal";
  context.mock.timers.enable({ apis: ["Date"], now: Date.parse("2026-12-28T12:00:00-05:00") });
  const first = currentDay(zone);
  const device = currentDay();
  assert.deepEqual(first, monday);
  assert.deepEqual(device, monday);
  // Each zone keeps its own: by now it is the 29th on the device, and not yet in Montreal.
  context.mock.timers.setTime(Date.parse("2026-12-28T23:59:59-05:00"));
  assert.deepEqual(currentDay(), { year: 2026, month: 12, day: 29 });
  assert.equal(currentDay(zone), first);
  context.mock.timers.setTime(Date.parse("2026-12-29T00:00:00-05:00"));
  const next = currentDay(zone);
  assert.deepEqual(next, { year: 2026, month: 12, day: 29 });
  assert.equal(currentDay(zone), next);
});
