import type { FirstStart } from "../../first-start";
import { personalChoices, timeZones } from "../../formats";
import { useFormats, useText } from "../../language";
import { capitalised, zoneName } from "../../names";
import { Field } from "../../parts/Field";
import { Select } from "../../parts/Select";
import { StepForm, useField } from "./StepForm";
import styles from "./TheHousehold.module.css";

/** A day of the week, from 1 for Monday: 1 January 2024 was one. */
const weekday = (day: number) => ({ year: 2024, month: 1, day });

/** Step 2: what the household is called, and when its days and weeks begin. */
export function TheHousehold({ start }: { start: FirstStart }) {
  const text = useText();
  const { language, date } = useFormats();
  const field = useField(start);
  const { timeZone, firstDay } = start.answers;
  return (
    <>
      <p>{text("start.householdHelp")}</p>
      <StepForm start={start} action="start.next">
        <Field
          label={text("start.householdName")}
          autoComplete="off"
          capitals
          {...field("householdName")}
        />
        <Field label={text("start.name")} autoComplete="given-name" capitals {...field("name")} />
        <div className={styles.days}>
          <Select
            inForm
            label={text("start.timeZone")}
            options={timeZones().map((zone) => ({ value: zone, label: zoneName(zone) }))}
            value={timeZone}
            onChange={(zone) => start.change("timeZone", zone)}
          />
          <Select
            inForm
            label={text("formats.firstDay")}
            options={personalChoices.firstDay.map((day) => ({
              value: String(day),
              label: capitalised(date(weekday(day), { weekday: "long" }), language),
            }))}
            value={String(firstDay)}
            onChange={(day) => start.change("firstDay", Number(day))}
          />
          <p>{text("start.fromDevice")}</p>
        </div>
      </StepForm>
    </>
  );
}
