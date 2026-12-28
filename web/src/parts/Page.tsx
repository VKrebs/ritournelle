import type { ReactNode } from "react";
import { type TextName, useText } from "../language";
import styles from "./Page.module.css";

type Props = { title: TextName; children: ReactNode };

/** A screen: its heading, then its content. */
export function Page({ title, children }: Props) {
  const text = useText();
  return (
    <main className={styles.page}>
      {/* It takes the focus after a move to this screen. */}
      <h1 className={styles.title} tabIndex={-1}>
        {text(title)}
      </h1>
      {children}
    </main>
  );
}
