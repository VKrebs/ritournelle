import type { ReactNode } from "react";
import type { Text } from "../language";
import styles from "./Button.module.css";

type Props = { onClick?: () => void } & (
  | { variant?: "plain" | "outline"; children: Text }
  // A picture alone says nothing to a screen reader, so it comes with a label.
  | { variant: "icon"; label: Text; children: ReactNode }
);

export function Button(props: Props) {
  return (
    <button
      type="button"
      className={styles[props.variant ?? "plain"]}
      aria-label={props.variant === "icon" ? props.label : undefined}
      // The same words for those who point at the picture.
      title={props.variant === "icon" ? props.label : undefined}
      onClick={props.onClick}
    >
      {props.children}
    </button>
  );
}
