// The first start of a server: four steps, one screen each. What they do is in `first-start.ts`.
import { useEffect, useId, useRef } from "react";
import type { FirstStart as Start } from "../first-start";
import { stepTitles } from "../first-start";
import { useText } from "../language";
import { Button } from "../parts/Button";
import { focusHeading, Page } from "../parts/Page";
import styles from "./FirstStart.module.css";
import { RecoveryCode } from "./first-start/RecoveryCode";
import { SetupCode } from "./first-start/SetupCode";
import { SignInChoice } from "./first-start/SignInChoice";
import { TheHousehold } from "./first-start/TheHousehold";

const steps = { 1: SetupCode, 2: TheHousehold, 3: SignInChoice, 4: RecoveryCode } as const;

export function FirstStart({ start }: { start: Start }) {
  const text = useText();
  const { step, problem, doing, mark } = start;
  const shown = useRef(step);
  const place = useId();
  const Content = steps[step];

  // So that the browser's own Back comes back to where one is.
  useEffect(mark, [mark]);

  // To the field that is wrong, once the words are under it. Or else a new step starts at its top,
  // and a screen reader says where one is.
  useEffect(() => {
    const isNew = shown.current !== step;
    shown.current = step;
    if (problem !== null && problem.under !== "button") {
      document.querySelector<HTMLElement>("main form [aria-invalid]")?.focus();
    } else if (isNew) {
      window.scrollTo(0, 0);
      focusHeading();
    }
  }, [step, problem]);

  return (
    <Page
      title={stepTitles[step - 1] as (typeof stepTitles)[number]}
      describedBy={place}
      above={
        <div className={styles.above}>
          <p id={place}>{text("start.step", { step, steps: stepTitles.length })}</p>
          {step > 1 && (
            <Button busy={doing !== null} onClick={start.back}>
              {text("start.back")}
            </Button>
          )}
        </div>
      }
    >
      <div className={styles.column}>
        <Content start={start} />
      </div>
    </Page>
  );
}
