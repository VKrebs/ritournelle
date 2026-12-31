import type { FirstStart } from "../../first-start";
import { useText } from "../../language";
import { Field } from "../../parts/Field";
import styles from "./SetupCode.module.css";
import { StepForm, useField } from "./StepForm";

/** What shows the code where the server runs as `docs/hosting.md` says. */
const command = "docker compose logs --no-log-prefix ritournelle";

/** Step 1: the code that only whoever runs the server can read. */
export function SetupCode({ start }: { start: FirstStart }) {
  const text = useText();
  const field = useField(start);
  return (
    <>
      <p>{text("start.codeHelp")}</p>
      <p>{text("start.codeWithDocker")}</p>
      {/* No translation of the browser may touch it, and no word of it is broken. */}
      <p className={styles.command} translate="no">
        {command.split(" ").map((word) => (
          <span key={word} className={styles.word}>{`${word} `}</span>
        ))}
      </p>
      <p>{text("start.codeElsewhere")}</p>
      <StepForm start={start} action="start.next">
        <Field label={text("start.code")} autoComplete="off" {...field("code")} />
      </StepForm>
    </>
  );
}
