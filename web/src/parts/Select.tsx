import { useId } from "react";
import type { Formatted } from "../formats";
import type { Text } from "../language";
import styles from "./Select.module.css";

type Props<Value extends string> = {
  label: Text;
  /** For a list that its place and its choices explain: small, and only heard with its label. */
  quiet?: boolean;
  /** For a list among the fields of a form: as wide as they are, and with a label like theirs. */
  inForm?: boolean;
  /** A label that is no text is what formats write, such as a date: the same in every language. */
  options: readonly { value: Value; label: Text | Formatted; lang?: string }[];
  value: Value;
  onChange: (value: Value) => void;
};

/** A list to choose one from, with its label above it: for many choices. */
export function Select<Value extends string>(props: Props<Value>) {
  const { label, quiet = false, inForm = false, options, value, onChange } = props;
  const id = useId();
  return (
    <div className={inForm ? styles.among : styles.select}>
      {!quiet && (
        <label htmlFor={id} className={inForm ? styles.strong : undefined}>
          {label}
        </label>
      )}
      <div className={inForm ? styles.wide : styles.box}>
        <select
          id={id}
          aria-label={quiet ? label : undefined}
          className={quiet ? styles.quiet : styles.field}
          value={value}
          // The list has these options only.
          onChange={(event) => onChange(event.target.value as Value)}
        >
          {options.map((option) => (
            <option key={option.value} value={option.value} lang={option.lang}>
              {option.label}
            </option>
          ))}
        </select>
        {/* The browser's own arrow takes room that a long choice needs on a narrow phone. */}
        <svg className={styles.arrow} viewBox="0 0 2 1" aria-hidden="true">
          <path d="M0 0H2L1 1Z" fill="currentColor" />
        </svg>
      </div>
    </div>
  );
}
