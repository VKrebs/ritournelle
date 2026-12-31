import { type HTMLInputAutoCompleteAttribute, type ReactNode, type Ref, useId } from "react";
import type { Text } from "../language";
import styles from "./Field.module.css";

export type FieldProps = {
  label: Text;
  value: string;
  onChange: (value: string) => void;
  autoComplete: HTMLInputAutoCompleteAttribute;
  /** What is wrong with it. The line under it has room for that, so that nothing moves. */
  error?: Text | null;
  /** The `id` of the element that says what is wrong, if that is under another field. */
  errorIn?: string | null;
  /** The `id` of the line under this one, for another field to name in its `errorIn`. */
  errorId?: string;
  /** Something to know about what is in it, which is not wrong. It takes the place of an error. */
  hint?: Text | null;
  /** Whether a screen reader says it by itself, as it appears while someone is in the field. */
  live?: boolean;
  /** For the name of a person or a household, which begins with a capital. */
  capitals?: boolean;
  /** Someone goes on to something else. */
  onLeave?: () => void;
  /** It cannot be changed for now, as what is in it is being used. */
  readOnly?: boolean;
  ref?: Ref<HTMLInputElement>;
};

type Props = FieldProps & {
  type?: "text" | "password";
  /** At the end of the line of its label. */
  note?: ReactNode;
  /** Beside it, such as a button. */
  children?: ReactNode;
  onKey?: (event: KeyboardEvent) => void;
};

/**
 * Something to type in, with its label above it. It is for names and secrets: nothing corrects them
 * or gives them a capital, and no spelling service gets them.
 */
export function Field(props: Props) {
  const { label, value, error = null, errorIn = null, hint = null, onKey } = props;
  const id = useId();
  const ownErrorId = useId();
  const errorId = props.errorId ?? ownErrorId;
  const describedBy = error === null ? errorIn : errorId;
  const described = describedBy ?? (hint === null ? undefined : errorId);
  return (
    <div className={styles.field}>
      <div className={styles.top}>
        <label htmlFor={id} className={styles.label}>
          {label}
        </label>
        {props.note}
      </div>
      <div className={styles.row}>
        <input
          ref={props.ref}
          id={id}
          className={styles.input}
          type={props.type ?? "text"}
          name={props.autoComplete}
          autoComplete={props.autoComplete}
          autoCapitalize={props.capitals ? "words" : "none"}
          autoCorrect="off"
          spellCheck={false}
          readOnly={props.readOnly}
          value={value}
          onChange={(event) => props.onChange(event.target.value)}
          onBlur={props.onLeave}
          onKeyDown={(event) => onKey?.(event.nativeEvent)}
          onKeyUp={(event) => onKey?.(event.nativeEvent)}
          aria-invalid={describedBy === null ? undefined : true}
          aria-describedby={described}
        />
        {props.children}
      </div>
      {/* Mostly not said by itself: the field gets the focus, and a screen reader says this too. */}
      <p
        id={errorId}
        className={error === null ? styles.hint : styles.error}
        role={props.live ? "status" : undefined}
      >
        {error ?? hint}
      </p>
    </div>
  );
}
