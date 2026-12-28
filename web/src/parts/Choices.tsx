import type { Text } from "../language";
import styles from "./Choices.module.css";

type Props<Value extends string> = {
  legend: Text;
  /** Sets the group apart from others on the screen. */
  name: string;
  /** `lang` is the language of a label that is not in the language of the app. */
  options: readonly { value: Value; label: Text; lang?: string }[];
  value: Value;
  onChange: (value: Value) => void;
};

/** A section of a screen with a few buttons, to choose one from. */
export function Choices<Value extends string>(props: Props<Value>) {
  const { legend, name, options, value, onChange } = props;
  return (
    <fieldset className={styles.group}>
      {/* The heading of the section names the group. */}
      <legend className={styles.legend}>
        <h2>{legend}</h2>
      </legend>
      <div className={styles.choices}>
        {options.map((option) => (
          <label key={option.value} className={styles.choice} lang={option.lang}>
            <input
              type="radio"
              name={name}
              className={styles.radio}
              checked={value === option.value}
              onChange={() => onChange(option.value)}
              // A tap on what is chosen already is no change, but may ask for it again.
              onClick={() => {
                if (value === option.value) {
                  onChange(option.value);
                }
              }}
            />
            {option.label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}
