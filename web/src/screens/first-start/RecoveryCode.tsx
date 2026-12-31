import { useEffect, useRef, useState } from "react";
import type { FirstStart } from "../../first-start";
import { type Text, type TextName, useText } from "../../language";
import { Button } from "../../parts/Button";
import { Field } from "../../parts/Field";
import { productName } from "../../product";
import styles from "./RecoveryCode.module.css";
import { StepForm, useField } from "./StepForm";

/** Gives the browser a text to save, as a file of this name, and what ends its address. */
function save(name: Text, content: string): () => void {
  const address = URL.createObjectURL(new Blob([content], { type: "text/plain;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = address;
  link.download = name;
  link.click();
  return () => URL.revokeObjectURL(address);
}

/** Step 4: the code that is worth as much as the password, which nobody is shown again. */
export function RecoveryCode({ start }: { start: FirstStart }) {
  const text = useText();
  const field = useField(start);
  const [copied, setCopied] = useState<TextName | null>(null);
  const { recoveryCode, renewed, answers } = start;

  /** Ends the address of what was saved. Not at once, as some browsers read it a little later. */
  const endSaved = useRef(() => {});
  useEffect(() => () => endSaved.current(), []);

  const from = { userName: answers.userName, address: window.location.origin };

  async function copy() {
    setCopied(null);
    try {
      await navigator.clipboard.writeText(recoveryCode);
      setCopied("recovery.copied");
    } catch {
      setCopied("recovery.notCopied");
    }
  }

  return (
    <>
      {renewed && <p className={styles.strong}>{text("start.recoveryNew")}</p>}
      <p>{text("start.recoveryHelp")}</p>
      {/* No translation of the browser may touch it. */}
      <p className={styles.code} data-recovery-code="" translate="no">
        {recoveryCode.split("-").map((group, at) => (
          // Groups can be alike, and never change places.
          <span key={at}>{`${group} `}</span>
        ))}
      </p>
      {/* A sheet of paper lies about for years. */}
      <p className={styles.paper}>{text("recovery.printed", from)}</p>
      <p className={styles.strong}>{text("start.recoveryWarning")}</p>
      <div className={styles.ways}>
        <Button variant="outline" onClick={copy}>
          {text("recovery.copy")}
        </Button>
        <Button
          variant="outline"
          onClick={() => {
            const about = { ...from, code: recoveryCode, name: productName };
            endSaved.current();
            endSaved.current = save(text("recovery.fileName"), text("recovery.file", about));
          }}
        >
          {text("recovery.save")}
        </Button>
        <Button variant="outline" onClick={() => window.print()}>
          {text("recovery.print")}
        </Button>
        <p role="status">{copied && text(copied)}</p>
      </div>
      <div className={styles.confirm}>
        <StepForm start={start} action="start.create">
          <Field label={text("start.lastFour")} autoComplete="off" {...field("lastFour")} />
        </StepForm>
      </div>
    </>
  );
}
