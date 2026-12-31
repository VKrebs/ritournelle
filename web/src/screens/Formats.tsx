// "Dates and numbers", a section of Household: the country whose habits the app follows, what a
// person changed of them, and what that gives.
import { useState } from "react";
import {
  type Formats as CountryFormats,
  type Formatted,
  formatsFor,
  type Personal,
  personalChoices,
  regions,
} from "../formats";
import { type TextName, useFormats, useText } from "../language";
import { capitalised, countriesByName } from "../names";
import { Select } from "../parts/Select";
import { usePersonal, useRegion } from "../region";
import { useToday } from "../session";
import styles from "./Formats.module.css";

/** A day of the week, from 1 for Monday: 1 January 2024 was one. */
const weekday = (day: number) => ({ year: 2024, month: 1, day });

// The same whatever day it is, and with a day and a month that cannot be mistaken for each other.
const sampleDay = { year: 2026, month: 12, day: 28 };
// Made when it is used: a moment made once would show another time after a move to another zone.
const sampleTime = () => new Date(2026, 11, 28, 14, 30);
const amount = 1000.5;

/** Each part that can be changed, with what some formats write of it. */
const parts: readonly {
  part: keyof Personal;
  label: TextName;
  write: (formats: CountryFormats) => Formatted;
}[] = [
  {
    part: "firstDay",
    label: "formats.firstDay",
    write: (formats) => formats.date(weekday(formats.firstDay), { weekday: "long" }),
  },
  { part: "dates", label: "formats.dates", write: (formats) => formats.date(sampleDay, {}) },
  { part: "hours", label: "formats.time", write: (formats) => formats.time(sampleTime()) },
  { part: "numbers", label: "formats.numbers", write: (formats) => formats.number(amount) },
];

/** A list for each part, which shows the country's habit first: the way back to it. */
function Personalise() {
  const text = useText();
  const { language, region } = useFormats();
  const [personal, setPersonal] = usePersonal();
  // Open if something is changed as the part is drawn; then it stays as people leave it.
  const [openAtFirst] = useState(() => Object.keys(personal).length > 0);
  const country = formatsFor(language, region);
  const changes = Object.keys(personal).length;
  return (
    <details open={openAtFirst}>
      <summary className={styles.summary}>
        {text("formats.personalise", { count: changes })}
      </summary>
      <div className={styles.lists}>
        {parts.map(({ part, label, write }) => (
          <Select
            key={part}
            label={text(label)}
            options={[
              {
                value: "",
                label: capitalised(
                  text("formats.sameAsCountry", { example: write(country) }),
                  language,
                ),
              },
              ...personalChoices[part].map((choice) => ({
                value: String(choice),
                label: capitalised(
                  write(formatsFor(language, region, { [part]: choice })),
                  language,
                ),
              })),
            ]}
            value={String(personal[part] ?? "")}
            // "" is none of the choices: the country's.
            onChange={(chosen) =>
              setPersonal({
                [part]: personalChoices[part].find((choice) => String(choice) === chosen),
              })
            }
          />
        ))}
      </div>
    </details>
  );
}

export function Formats() {
  const text = useText();
  const { language, firstDay } = useFormats();
  const [region, setRegion] = useRegion();
  const today = useToday();
  return (
    <section className={styles.formats}>
      <h2>{text("formats.title")}</h2>
      <Select
        label={text("formats.country")}
        options={[
          { value: "", label: text("device.same") },
          ...countriesByName(regions, language).map(({ region, name }) => ({
            value: region,
            label: name,
          })),
        ]}
        value={region ?? ""}
        onChange={(chosen) => setRegion(chosen || null)}
      />
      {/* Said politely when it changes. */}
      <p role="status">
        {text("formats.example", {
          day: today,
          time: sampleTime(),
          amount,
          first: weekday(firstDay),
        })}
      </p>
      <Personalise />
    </section>
  );
}
