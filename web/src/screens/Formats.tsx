// "Dates and numbers", a section of Household: the country whose habits the app follows, and what
// that gives.
import { regions } from "../formats";
import { useFormats, useText } from "../language";
import { countriesByName } from "../names";
import { Select } from "../parts/Select";
import { useRegion } from "../region";
import styles from "./Formats.module.css";

export function Formats() {
  const text = useText();
  const { language, firstDay } = useFormats();
  const [region, setRegion] = useRegion();
  const today = new Date();
  return (
    <section className={styles.formats}>
      <h2>{text("formats.title")}</h2>
      <Select
        label={text("formats.country")}
        options={[
          { value: "", label: text("display.device") },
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
          time: new Date(today.getFullYear(), today.getMonth(), today.getDate(), 14, 30),
          amount: 1000.5,
          // A day of the week that weeks start on: 1 January 2024 was a Monday.
          first: new Date(2024, 0, firstDay),
        })}
      </p>
    </section>
  );
}
