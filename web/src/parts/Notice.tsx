import type { ReactNode } from "react";
import type { Text } from "../language";
import styles from "./Notice.module.css";

/** Something to know about the app as it runs here: one or more of `Offer`. */
export function Notice({ name, children }: { name: Text; children: ReactNode }) {
  return (
    <section className={styles.notice} aria-label={name}>
      {children}
    </section>
  );
}
