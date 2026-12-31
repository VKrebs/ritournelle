import { useEffect, useState } from "react";
import { loadCommon } from "../../common-passwords";
import { type FirstStart, isSpaced } from "../../first-start";
import { useText } from "../../language";
import { Field } from "../../parts/Field";
import { PasswordField } from "../../parts/PasswordField";
import { isSame, passwordProblem } from "../../passwords";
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
  const spaced = isSpaced(password);
  const problem = password === "" ? null : passwordProblem(password, userName);
  const paused = usePaused(password, problem !== null || spaced);
  const typed = field("password");
  const repeated = field("again");
  const [shown, setShown] = useState(false);
  /** Whether the second field was left. While someone types in it, nothing is wrong yet. */
  const [left, setLeft] = useState(false);
  const differs = left && repeated.value !== "" && !isSame(password, repeated.value);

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
          shown={shown}
          onShow={setShown}
          {...typed}
          error={typed.error ?? (paused && problem !== null ? text(problem) : null)}
          hint={paused && spaced ? text("start.spaceInPassword") : null}
        />
        <PasswordField
          label={text("start.again")}
          autoComplete="new-password"
          live
          shown={shown}
          {...repeated}
          onChange={(value) => {
            setLeft(false);
            repeated.onChange(value);
          }}
          onLeave={() => setLeft(true)}
          error={repeated.error ?? (differs ? text("start.notTheSame") : null)}
        />
      </StepForm>
    </>
  );
}
