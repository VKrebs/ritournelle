import type { ReactNode } from "react";
import { type TextName, useText } from "../language";
import styles from "./Page.module.css";

type Props = { title: TextName; children: ReactNode };

/** Puts the focus on the heading of the screen, so that a screen reader says where one is. */
export function focusHeading(options?: FocusOptions): void {
  document.querySelector<HTMLElement>("main h1")?.focus(options);
}

/** A screen: its heading, then its content. */
export function Page({ title, children }: Props) {
  const text = useText();
  return (
    <main className={styles.page}>
      {/* It takes the focus after a move to this screen, and after a notice is closed. */}
      <h1 className={styles.title} tabIndex={-1}>
        {text(title)}
      </h1>
      {children}
    </main>
  );
}
