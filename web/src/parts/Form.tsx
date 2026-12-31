import { type FormEvent, type ReactNode, useRef } from "react";
import type { Text } from "../language";
import { Button } from "./Button";
import styles from "./Form.module.css";
import { useDoing } from "./Waiting";

type Props = {
  /** The fields. */
  children: ReactNode;
  /** What the button says. */
  action: Text;
  onSubmit: () => void;
  /** What goes on since it was sent. Until that is over, it cannot be sent again. */
  doing: Text | null;
  /** What came of it, if no field says that. */
  message: Text | null;
  /** Why it cannot be sent for now: the time left, which no screen reader says each second. */
  pause?: Text | null;
  /** Whether a question in `help` waits for its answer. Until then it cannot be sent either. */
  asking?: boolean;
  /** Something to press that helps, under the message. */
  help?: ReactNode;
};

/** Fields with one button, and room under it for what comes of it, so that nothing moves. */
export function Form(props: Props) {
  const { children, action, onSubmit, doing, message, pause = null, asking = false, help } = props;
  const button = useRef<HTMLButtonElement>(null);
  const said = useDoing(doing);
  const busy = doing !== null || pause !== null || asking;

  function submit(event: FormEvent) {
    event.preventDefault();
    if (busy) {
      return;
    }
    // From a field too. So a field that then gets the focus is said by a screen reader, with what
    // is wrong in it, also if it is the one that was left.
    button.current?.focus();
    onSubmit();
  }

  return (
    // `post`, so that no browser ever puts what is typed here into an address.
    <form className={styles.form} method="post" noValidate onSubmit={submit}>
      {children}
      <div className={styles.action}>
        <Button ref={button} variant="main" submits busy={busy}>
          {action}
        </Button>
      </div>
      <div className={styles.message}>
        <p role="status">{said ?? message}</p>
        {pause !== null && <p>{pause}</p>}
        {help}
      </div>
    </form>
  );
}
