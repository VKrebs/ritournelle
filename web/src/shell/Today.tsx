import { type Day, useDay } from "../day";
import { useFormats, useText } from "../language";
import { capitalised } from "../names";
import styles from "./Today.module.css";

/** The day as `datetime` takes it. */
function isoDay({ year, month, day }: Day): string {
  const twoDigits = (part: number) => String(part).padStart(2, "0");
  return `${year}-${twoDigits(month)}-${twoDigits(day)}`;
}

/** Which day it is today. */
export function Today() {
  const text = useText();
  const { language } = useFormats();
  const today = useDay();
  return (
    <time className={styles.today} dateTime={isoDay(today)}>
      {capitalised(text("header.today", { today }), language)}
    </time>
  );
}
