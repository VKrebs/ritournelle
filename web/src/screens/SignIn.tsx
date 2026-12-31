// The way in for whoever has a user name and a password. There is no way to register: people come
// into a household by its invitation.
import { useEffect, useId, useRef, useState } from "react";
import { useCountdown } from "../countdown";
import { failureTexts, needsLoading } from "../failures";
import { Failed, type Failure, failureOf } from "../keeper";
import { type TextName, useText } from "../language";
import { Button } from "../parts/Button";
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
type Problem = { said: TextName; under: FieldName | "button"; failure: Failure | null };

const empty = (under: FieldName): Problem => ({
  said: under === "userName" ? "signIn.noUserName" : "signIn.noPassword",
  under,
  failure: null,
});

function problemOf(failure: Failure): Problem {
  const under =
    failure === "wrong" ? "password" : failure === "bad_user_name" ? "userName" : "button";
  // Here it is a question, as nobody is signed in who would have to sign out first.
  const said = failure === "out_of_step" ? "signIn.older" : failureTexts[failure];
  return { said, under, failure };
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
      <p className={styles.column}>{text("notice.insecure")}</p>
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

  /** With `acceptOlder`, although the server has an older state: the person decided so. */
  async function send(acceptOlder: boolean) {
    // Phones add a space after the name that they suggest.
    const name = userName.trim();
    setSpaced(false);
    if (name === "" || password === "") {
      setProblem(empty(name === "" ? "userName" : "password"));
      return;
    }
    if (!acceptOlder) {
      // Otherwise the question stays until its answer has led somewhere, and the focus with it.
      setProblem(null);
    }
    setTried(true);
    setGoing(true);
    try {
      // The areas take the place of this screen then.
      await signIn(name, password, acceptOlder);
    } catch (error) {
      const failure = failureOf(error);
      if (failure === "wrong") {
        setPassword("");
        setSpaced(password !== password.trim());
      } else if (error instanceof Failed && failure === "wait") {
        wait(error.seconds ?? 0);
      }
      setProblem(problemOf(failure));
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
  const asking = problem?.failure === "out_of_step";
  // What came before the first try. It stands under the button too, so that the fields never move.
  const before = tried
    ? null
    : why !== null
      ? failureTexts[why]
      : tellingLasts
        ? "signIn.telling"
        : null;
  const waited = problem?.failure === "wait" && left === 0;
  const message = waited
    ? "signIn.again"
    : spaced
      ? "signIn.spaceInPassword"
      : problem?.under === "button"
        ? problem.said
        : before;

  return (
    <Page title="signIn.title">
      <div className={styles.column}>
        <Form
          action={text("signIn.action")}
          onSubmit={() => send(false)}
          asking={asking}
          doing={going ? text("signIn.doing") : null}
          message={message && text(message)}
          pause={left > 0 ? text("signIn.left", { seconds: left }) : null}
          help={
            asking ? (
              <div className={styles.answers}>
                {/* The careful one first. */}
                <Button variant="outline" busy={going} onClick={notNow}>
                  {text("signIn.notNow")}
                </Button>
                <Button variant="outline" busy={going} onClick={() => send(true)}>
                  {text("signIn.goOn")}
                </Button>
              </div>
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
      </div>
    </Page>
  );
}
