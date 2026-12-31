import { useEffect, useState } from "react";
import { loadCommon } from "../../common-passwords";
import type { FirstStart } from "../../first-start";
import { useText } from "../../language";
import { Field } from "../../parts/Field";
import { PasswordField } from "../../parts/PasswordField";
import { passwordProblem } from "../../passwords";
import { StepForm, useField } from "./StepForm";

/** Someone who has typed nothing for so long, in milliseconds, is looking at what they typed. */
const pause = 1000;

/** Whether typing has stopped, since the password was right or empty the last time. */
function usePaused(password: string, isWrong: boolean): boolean {
  const [paused, setPaused] = useState(false);
  // Each key changes the password, and so begins the wait again.
  useEffect(() => {
    if (!isWrong) {
      setPaused(false);
      return;
    }
    const timer = window.setTimeout(() => setPaused(true), pause);
    return () => window.clearTimeout(timer);
  }, [password, isWrong]);
  return paused;
}

/** Step 3: the user name and the password. */
export function SignInChoice({ start }: { start: FirstStart }) {
  const text = useText();
  const field = useField(start);
  const { userName, password } = start.answers;
  const spaced = password !== password.trim();
  const problem = password === "" ? null : passwordProblem(password, userName);
  const paused = usePaused(password, problem !== null || spaced);
  const typed = field("password");

  useEffect(() => {
    // It is asked for again as the step ends, which then says that it did not come.
    loadCommon().catch(() => {});
  }, []);

  return (
    <>
      <p>{text("start.signInHelp")}</p>
      <StepForm start={start} action="start.next">
        <Field label={text("signIn.userName")} autoComplete="username" {...field("userName")} />
        <PasswordField
          label={text("signIn.password")}
          autoComplete="new-password"
          live
          {...typed}
          error={typed.error ?? (paused && problem !== null ? text(problem) : null)}
          hint={paused && spaced ? text("start.spaceInPassword") : null}
        />
      </StepForm>
    </>
  );
}
