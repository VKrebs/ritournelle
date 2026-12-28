import { useDay } from "../day";
import { useFormats, useText } from "../language";
import { capitalised } from "../names";
import styles from "./Today.module.css";

/** The day as `datetime` takes it, from the date on this device: the one in UTC can be another. */
function isoDay(day: Date): string {
  const twoDigits = (part: number) => String(part).padStart(2, "0");
  return `${day.getFullYear()}-${twoDigits(day.getMonth() + 1)}-${twoDigits(day.getDate())}`;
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
