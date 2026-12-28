import { useId } from "react";
import type { Text } from "../language";
import styles from "./Select.module.css";

type Props<Value extends string> = {
  label: Text;
  options: readonly { value: Value; label: Text; lang?: string }[];
  value: Value;
  onChange: (value: Value) => void;
};

/** A list to choose one from, with its label above it: for many choices. */
export function Select<Value extends string>({ label, options, value, onChange }: Props<Value>) {
  const id = useId();
  return (
    <div className={styles.select}>
      <label htmlFor={id}>{label}</label>
      <select
        id={id}
        className={styles.field}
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
    </div>
  );
}
