import { useState } from "react";
import { useText } from "../language";
import { Button } from "./Button";
import { Field, type FieldProps } from "./Field";
import styles from "./PasswordField.module.css";

type Props = FieldProps & {
  /** For a password that is typed twice: whether both are shown. */
  shown?: boolean;
  /** What the eye does then. The second of the two has none. */
  onShow?: (shown: boolean) => void;
};

/** A field for a password, which can be shown, and which tells that Caps Lock is on. */
export function PasswordField({ shown: both, onShow, ...props }: Props) {
  const text = useText();
  const [own, setOwn] = useState(false);
  const [shown, show] = both === undefined ? [own, setOwn] : [both, onShow];
  const [capsLock, setCapsLock] = useState(false);
  return (
    <Field
      {...props}
      // Hidden while it is used, so that no browser remembers it as an ordinary text.
      type={shown && !props.readOnly ? "text" : "password"}
      note={
        <span role="status" className={styles.note}>
          {capsLock && text("password.capsLock")}
        </span>
      }
      onKey={(event) => {
        // What a password manager sends looks like a key, and says nothing of this.
        if (event instanceof KeyboardEvent) {
          setCapsLock(event.getModifierState("CapsLock"));
        }
      }}
    >
      {show && (
        <Button
          variant="icon"
          label={text("password.show")}
          pressed={shown}
          onClick={() => show(!shown)}
        >
          {/* An eye. */}
          <svg className={styles.sign} viewBox="0 0 20 20" aria-hidden="true">
            <path d="M1.5 10Q10 0.5 18.5 10Q10 19.5 1.5 10Z" />
            <circle cx="10" cy="10" r="2.8" />
          </svg>
        </Button>
      )}
    </Field>
  );
}
