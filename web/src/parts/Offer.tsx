import type { ReactNode } from "react";
import styles from "./Offer.module.css";

/** A sentence, and beside it the button that goes with it: under it, where there is no room. */
export function Offer({ children, button }: { children: ReactNode; button: ReactNode }) {
  return (
    <div className={styles.offer}>
      <div className={styles.sentence}>{children}</div>
      {button}
    </div>
  );
}
