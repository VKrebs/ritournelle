import type { ReactNode } from "react";
import styles from "./Column.module.css";

/** A narrow column, for a screen with a few sentences and what to press. */
export function Column({ children }: { children: ReactNode }) {
  return <div className={styles.column}>{children}</div>;
}

/** Buttons beside each other, or under each other where there is no room. */
export function Buttons({ children }: { children: ReactNode }) {
  return <div className={styles.buttons}>{children}</div>;
}
