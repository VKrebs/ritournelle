import type { ReactNode } from "react";
import { type TextName, useText } from "../language";
import styles from "./Page.module.css";

type Props = {
  title: TextName;
  /** What stands over the heading, such as the way back. */
  above?: ReactNode;
  /** The `id` of something in `above` that a screen reader says after the heading. */
  describedBy?: string;
  children: ReactNode;
};

/** Puts the focus on the heading of the screen, so that a screen reader says where one is. */
export function focusHeading(options?: FocusOptions): void {
  document.querySelector<HTMLElement>("main h1")?.focus(options);
}

/** A screen: its heading, then its content. */
export function Page({ title, above, describedBy, children }: Props) {
  const text = useText();
  return (
    <main className={styles.page}>
      {above}
      {/* It takes the focus after a move to this screen, and after a notice is closed. */}
      <h1 className={styles.title} tabIndex={-1} aria-describedby={describedBy}>
        {text(title)}
      </h1>
      {children}
    </main>
  );
}
