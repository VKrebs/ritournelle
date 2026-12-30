import type { ReactNode, Ref } from "react";
import type { Text } from "../language";
import styles from "./Button.module.css";

type Props = {
  onClick?: () => void;
  /** While it is, a tap does nothing. It keeps the focus, which a disabled button would lose. */
  busy?: boolean;
  /** Sends the form that it is in. */
  submits?: boolean;
  ref?: Ref<HTMLButtonElement>;
} & (
  | { variant?: "plain" | "outline" | "main"; children: Text }
  // A picture alone says nothing to a screen reader, so it comes with a label. `pressed` is for one
  // that stays in, and out again after another tap.
  | { variant: "icon"; label: Text; pressed?: boolean; children: ReactNode }
);

export function Button(props: Props) {
  const { variant = "plain", busy = false, submits = false } = props;
  return (
    <button
      ref={props.ref}
      type={submits ? "submit" : "button"}
      className={styles[variant]}
      aria-label={props.variant === "icon" ? props.label : undefined}
      // The same words for those who point at the picture.
      title={props.variant === "icon" ? props.label : undefined}
      aria-pressed={props.variant === "icon" ? props.pressed : undefined}
      aria-disabled={busy || undefined}
      onClick={busy ? undefined : props.onClick}
    >
      {props.children}
    </button>
  );
}
