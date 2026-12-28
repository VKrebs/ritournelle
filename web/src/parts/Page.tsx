import type { ReactNode } from "react";
import { type TextName, useText } from "../language";
import type { productName } from "../product";
import styles from "./Page.module.css";

type Props = {
  title: TextName;
  /** Shown instead of the title: the name of the product, which is not in the language files. */
  heading?: typeof productName;
  children: ReactNode;
};

/** A screen: its heading, then its content. */
export function Page({ title, heading, children }: Props) {
  const text = useText();
  return (
    <main className={styles.page}>
      <h1>{heading ?? text(title)}</h1>
      {children}
    </main>
  );
}
