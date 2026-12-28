import { type Text, useText } from "../language";
import { Button } from "./Button";
import styles from "./Notice.module.css";

type Props = { name: Text; children: Text; onClose: () => void };

/** Something to know about the app as it runs here, which can be closed. */
export function Notice({ name, children, onClose }: Props) {
  const text = useText();
  return (
    <section className={styles.notice} aria-label={name}>
      <p className={styles.sentence}>{children}</p>
      <Button variant="outline" onClick={onClose}>
        {text("notice.close")}
      </Button>
    </section>
  );
}
