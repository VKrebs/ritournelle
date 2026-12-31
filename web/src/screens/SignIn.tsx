// The way in for whoever has a user name and a password. There is no way to register: people come
// into a household by its invitation.

import { useEffect, useId, useRef, useState } from "react";
import { useCountdown } from "../countdown";
import { failureTexts, needsLoading } from "../failures";
import { Failed, type Failure, failureOf, type Question } from "../keeper";
import { settledUserName } from "../keeper/form";
import { type TextName, useText } from "../language";
import { Button } from "../parts/Button";
import { Buttons, Column } from "../parts/Column";
import { Field } from "../parts/Field";
import { Form } from "../parts/Form";
import { focusHeading, Page } from "../parts/Page";
import { PasswordField } from "../parts/PasswordField";
import { LoadAgain } from "../parts/TryAgain";
import { moment, useLasts } from "../parts/Waiting";
import { signIn } from "../session";
import styles from "./SignIn.module.css";

type FieldName = "userName" | "password";

/** What came of the last try, where it is said, and the field that is to be typed again. */
type Problem = {
  said: TextName;
  under: FieldName | "button";
  failure: Failure | null;
  question: Question | null;
};

const empty = (under: FieldName): Problem => ({
  said: under === "userName" ? "signIn.noUserName" : "signIn.noPassword",
  under,
  failure: null,
  question: null,
});

/** The user name as the server counts the tries of it. */
const counted = (typed: string) => settledUserName(typed.trim());

function problemOf(error: unknown): Problem {
  const failure = failureOf(error);
  const question = error instanceof Failed ? error.question : null;
  const under =
    failure === "wrong" ? "password" : failure === "bad_user_name" ? "userName" : "button";
  // Whoever is signed in reads something else, as the question comes only here.
  const said = question && failure === "out_of_step" ? "signIn.older" : failureTexts[failure];
  return { said, under, failure, question };
}

type Props = {
  /** What whoever was signed in here should know. */
  why: Failure | null;
  /** Whether the server still has to hear that they signed out. */
  telling: boolean;
};

export function SignIn(props: Props) {
  // Without HTTPS nothing is asked for: whoever is on the way could change this very page.
  return window.isSecureContext ? <SignInForm {...props} /> : <Insecure />;
}

function Insecure() {
  const text = useText();
  return (
    <Page title="signIn.title">
      <Column>
        <p>{text("notice.insecure")}</p>
      </Column>
    </Page>
  );
}

function SignInForm({ why, telling }: Props) {
  const text = useText();
  const [userName, setUserName] = useState("");
  const [password, setPassword] = useState("");
  const [going, setGoing] = useState(false);
  const [tried, setTried] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  /** Whether the password that was wrong began or ended with a space, which is easily pasted. */
  const [spaced, setSpaced] = useState(false);
  const [left, wait] = useCountdown();
  /** The user name that has to wait. Every other one can be tried at once. */
  const [waiting, setWaiting] = useState<string | null>(null);
  const tellingLasts = useLasts(telling, moment);
  const userNameField = useRef<HTMLInputElement>(null);
  const passwordField = useRef<HTMLInputElement>(null);
  const passwordError = useId();

  // Once the words are under it, so that a screen reader finds them.
  useEffect(() => {
    if (problem?.under === "userName") {
      userNameField.current?.focus();
    } else if (problem?.under === "password") {
      passwordField.current?.focus();
    }
  }, [problem]);

  /** `accept` is what the person said yes to, if they were asked. */
  async function send(accept: Uint8Array | null) {
    // Phones add a space after the name that they suggest.
    const name = userName.trim();
    setSpaced(false);
    if (name === "" || password === "") {
      setProblem(empty(name === "" ? "userName" : "password"));
      return;
    }
    if (accept === null) {
      // Otherwise the question stays until its answer has led somewhere, and the focus with it.
      setProblem(null);
    }
    setTried(true);
    setGoing(true);
    try {
      // The areas take the place of this screen then.
      await signIn(name, password, accept);
    } catch (error) {
      const failure = failureOf(error);
      if (failure === "wrong") {
        setPassword("");
        setSpaced(password !== password.trim());
      } else if (error instanceof Failed && failure === "wait") {
        wait(error.seconds ?? 0);
        setWaiting(counted(name));
      }
      setProblem(problemOf(error));
      setGoing(false);
    }
  }

  const under = (field: FieldName) => (problem?.under === field ? text(problem.said) : null);

  function notNow() {
    setProblem(null);
    setPassword("");
    // The button that had the focus is gone.
    focusHeading();
  }

  // What was typed stays as it is until the person has answered, as the answer is about that.
  const question = problem?.question ?? null;
  const asking = question !== null;
  // What came before the first try. It stands under the button too, so that the fields never move.
  const before = tried
    ? null
    : why !== null
      ? failureTexts[why]
      : tellingLasts
        ? "signIn.telling"
        : null;
  const waits = waiting !== null && waiting === counted(userName);
  const paused = waits && left > 0;
  const about = problem?.failure === "wait" && !waits ? null : problem;
  const message = paused
    ? failureTexts.wait
    : about?.failure === "wait"
      ? "signIn.again"
      : spaced
        ? "signIn.spaceInPassword"
        : about?.under === "button"
          ? about.said
          : before;

  return (
    <Page title="signIn.title">
      <Column>
        <Form
          action={text("signIn.action")}
          onSubmit={() => send(null)}
          asking={asking}
          doing={going ? text("signIn.doing") : null}
          message={message && text(message, { missing: question?.missing ?? 0 })}
          pause={paused ? text("signIn.left", { seconds: left }) : null}
          help={
            question !== null ? (
              <Buttons>
                {/* The careful one first. */}
                <Button variant="outline" busy={going} onClick={notNow}>
                  {text("signIn.notNow")}
                </Button>
                <Button variant="outline" busy={going} onClick={() => send(question.accept)}>
                  {text(problem?.failure === "out_of_step" ? "signIn.goOn" : "signIn.goOnNew")}
                </Button>
              </Buttons>
            ) : (
              problem?.failure && needsLoading(problem.failure) && <LoadAgain />
            )
          }
        >
          <Field
            ref={userNameField}
            label={text("signIn.userName")}
            autoComplete="username"
            value={userName}
            onChange={setUserName}
            readOnly={going || asking}
            error={under("userName")}
            // One message for both, as nobody is told which of them is wrong.
            errorIn={problem?.failure === "wrong" ? passwordError : null}
          />
          <PasswordField
            ref={passwordField}
            label={text("signIn.password")}
            autoComplete="current-password"
            value={password}
            onChange={setPassword}
            readOnly={going || asking}
            error={under("password")}
            errorId={passwordError}
          />
        </Form>
        <details>
          <summary className={styles.forgot}>{text("signIn.forgot")}</summary>
          <p>{text("signIn.forgotHelp")}</p>
        </details>
        <p className={styles.invitation}>{text("signIn.invitation")}</p>
      </Column>
    </Page>
  );
}
