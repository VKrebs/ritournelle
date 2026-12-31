// The first start of a server, step by step: what was typed, where someone stands, and what went
// wrong. The screens are in `screens/first-start/`. Nothing is kept on the device, and the server
// has nothing before the end: whoever closes the page begins again.
import { useEffect, useState } from "react";
import { loadCommon } from "./common-passwords";
import { failureTexts } from "./failures";
import { deviceTimeZone } from "./formats";
import { Failed, type Failure, failureOf, keeper } from "./keeper";
import { type TextName, useFormats } from "./language";
import { isSame, passwordProblem } from "./passwords";
import { endsWith } from "./recovery-code";
import { setUp, setUpAlready } from "./session";
import { useSteps } from "./steps";

export const stepTitles = [
  "start.codeTitle",
  "start.householdTitle",
  "start.signInTitle",
  "start.recoveryTitle",
] as const satisfies readonly TextName[];

export type Step = 1 | 2 | 3 | 4;

export type Answers = {
  code: string;
  householdName: string;
  name: string;
  timeZone: string;
  /** `null` until someone chooses one: then it follows the country of the device. */
  firstDay: number | null;
  userName: string;
  password: string;
  /** The same once more, as a mistake that nobody saw would cost the household. */
  again: string;
  lastFour: string;
};

/** What is wrong, and under which field it is said. */
export type Problem = { said: TextName; under: keyof Answers | "button"; failure: Failure | null };

/** What the household is made from. The setup code is not: it only lets it in. */
const parts = ["householdName", "name", "timeZone", "firstDay", "userName", "password"] as const;

type Prepared = { answers: Answers; recoveryCode: string };

const nothing = (): Answers => ({
  code: "",
  householdName: "",
  name: "",
  timeZone: deviceTimeZone(),
  firstDay: null,
  userName: "",
  password: "",
  again: "",
  lastFour: "",
});

/** A name without the spaces that a keyboard adds, as the shared rules want it. */
const tidy = (name: string) => name.trim().replace(/\s+/g, " ");

/** The longest name, in characters as `can_be_a_name` in `crates/core/src/names.rs` counts them. */
const longestName = 50;

/** Whether it begins or ends with a space, which someone may have pasted along. */
export const isSpaced = (password: string) => password !== password.trim();

/** Which mistakes go when this is typed anew, besides its own. */
const alsoAbout: Partial<Record<keyof Answers, keyof Answers>> = {
  // A password can be too much like the user name, and the second has to be like the first.
  userName: "password",
  password: "again",
};

/** Longer than any code: something else was pasted. The server would not even read it. */
const longestCode = 64;

/** Where a failure of the keeper is said, if that is not under the button. */
const places: Partial<Record<Failure, [Step, keyof Answers]>> = {
  wrong_code: [1, "code"],
  bad_household_name: [2, "householdName"],
  bad_name: [2, "name"],
  bad_settings: [2, "timeZone"],
  bad_user_name: [3, "userName"],
};

export type FirstStart = ReturnType<typeof useFirstStart>;

/** `isNew`: whether the server has no household. Once it has, everything typed here is forgotten. */
export function useFirstStart(isNew: boolean) {
  const habits = useFormats();
  /** Whether the person decided to begin anew on a server that had a household. */
  const [anew, setAnew] = useState(false);
  const [answers, setAnswers] = useState(nothing);
  const [prepared, setPrepared] = useState<Prepared | null>(null);
  /** Whether a household was sent, and the server did not say that it is not there. The keeper
   *  knows it too, but its worker may stop. */
  const [sent, setSent] = useState(false);
  /** Whether another recovery code was shown before this one. */
  const [renewed, setRenewed] = useState(false);
  /** Whether only the setup code has to be typed again, as the server started again. */
  const [codeOnly, setCodeOnly] = useState(false);
  /** The password that was stopped once for its space. Whoever goes on with it means it. */
  const [stoppedFor, setStoppedFor] = useState<string | null>(null);
  const [doing, setDoing] = useState<TextName | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const steps = useSteps({
    active: isNew,
    busy: doing !== null,
    onBack: () => {
      setProblem(null);
      setCodeOnly(false);
    },
  });
  const step = steps.step as Step;
  const setStep: (step: Step) => void = steps.goTo;
  const firstDay = answers.firstDay ?? habits.firstDay;

  useEffect(() => {
    if (!isNew) {
      setAnew(false);
      setAnswers(nothing());
      setPrepared(null);
      setSent(false);
      setRenewed(false);
      setCodeOnly(false);
      setStoppedFor(null);
      setDoing(null);
      setProblem(null);
    }
  }, [isNew]);

  const wrong = (under: keyof Answers | "button", said: TextName) =>
    setProblem({ said, under, failure: null });

  /** Goes to where this failure can be mended, and says it there. */
  function fail(failure: Failure) {
    const [where, under] = places[failure] ?? [null, "button" as const];
    if (where !== null) {
      setStep(where);
    }
    setProblem({ said: failureTexts[failure], under, failure });
  }

  /** Does something that takes a while. Until it is over, nothing can be typed or sent. */
  async function during(what: TextName, run: () => Promise<void>) {
    setProblem(null);
    setDoing(what);
    try {
      await run();
    } catch (error) {
      fail(failureOf(error));
    }
    setDoing(null);
  }

  function checkCode() {
    if (answers.code.trim() === "") {
      return wrong("code", "start.noCode");
    }
    if (answers.code.trim().length > longestCode) {
      return fail("wrong_code");
    }
    return during("start.checking", async () => {
      try {
        await keeper.checkCode(answers.code);
      } catch (error) {
        if (failureOf(error) === "already_set_up") {
          return setUpAlready(sent);
        }
        throw error;
      }
      setStep(codeOnly ? 4 : 2);
      setCodeOnly(false);
    });
  }

  function nameHousehold() {
    const [householdName, name] = [tidy(answers.householdName), tidy(answers.name)];
    if (householdName === "") {
      return wrong("householdName", "start.noHouseholdName");
    }
    if ([...householdName].length > longestName) {
      return wrong("householdName", "start.longName");
    }
    if (name === "") {
      return wrong("name", "start.noName");
    }
    if ([...name].length > longestName) {
      return wrong("name", "start.longName");
    }
    setAnswers({ ...answers, householdName, name });
    setProblem(null);
    setStep(3);
  }

  function chooseSignIn() {
    const chosen = { ...answers, firstDay, userName: answers.userName.trim() };
    if (chosen.userName === "") {
      return wrong("userName", "signIn.noUserName");
    }
    if (chosen.password === "") {
      return wrong("password", "signIn.noPassword");
    }
    return during("start.preparing", async () => {
      await loadCommon().catch(() => {
        throw new Failed("not_loaded");
      });
      const weak = passwordProblem(chosen.password, chosen.userName);
      if (weak !== null) {
        return wrong("password", weak);
      }
      if (chosen.again === "") {
        return wrong("again", "start.noAgain");
      }
      if (!isSame(chosen.password, chosen.again)) {
        return wrong("again", "start.notTheSame");
      }
      if (isSpaced(chosen.password) && chosen.password !== stoppedFor) {
        setStoppedFor(chosen.password);
        return wrong("password", "start.spaceMeant");
      }
      // What was written down holds as long as nothing changed.
      if (prepared === null || parts.some((part) => prepared.answers[part] !== chosen[part])) {
        const { lastFour: _, again: __, ...input } = chosen;
        try {
          const { recoveryCode } = await keeper.prepare({ ...input, sentBefore: sent });
          // Had the server taken the one before, there would be no other.
          setSent(false);
          setPrepared({ answers: chosen, recoveryCode });
          setRenewed(renewed || prepared !== null);
          setAnswers({ ...chosen, lastFour: "" });
        } catch (error) {
          const failure = failureOf(error);
          if (failure === "set_up_before") {
            return setUpAlready(true);
          }
          if (failure !== "set_up_unknown" || prepared === null) {
            throw error;
          }
          // The server may have the household that was sent. So that one is shown again.
          setAnswers({ ...prepared.answers, code: answers.code });
          setStep(4);
          return fail("set_up_unknown");
        }
      }
      setStep(4);
    });
  }

  function create() {
    if (prepared === null) {
      return;
    }
    if (answers.lastFour.trim() === "") {
      return wrong("lastFour", "start.noLastFour");
    }
    if (!endsWith(prepared.recoveryCode, answers.lastFour)) {
      return wrong("lastFour", "start.wrongLastFour");
    }
    return during("start.creating", async () => {
      try {
        // The areas take the place of this screen then.
        await setUp(sent);
      } catch (error) {
        const failure = failureOf(error);
        if (failure === "unreachable" || failure === "failed") {
          // `failed` too: the worker may have stopped just after it was sent.
          setSent(true);
        }
        if (failure === "wrong_code") {
          setSent(false);
          setCodeOnly(true);
        } else if (failure === "not_prepared") {
          setPrepared(null);
          setRenewed(true);
          setStep(3);
        }
        throw error;
      }
    });
  }

  return {
    anew,
    beginAnew: () => setAnew(true),
    step,
    answers: { ...answers, firstDay },
    recoveryCode: prepared?.recoveryCode ?? "",
    renewed,
    mark: steps.mark,
    doing,
    problem,
    /** Takes what is typed. What was wrong with it is not said any more. */
    change(part: keyof Answers, value: string | number) {
      setAnswers({ ...answers, [part]: value });
      const about: (string | undefined)[] = [part, alsoAbout[part]];
      setProblem(about.includes(problem?.under) ? null : problem);
    },
    back() {
      setProblem(null);
      setCodeOnly(false);
      setStep(Math.max(1, step - 1) as Step);
    },
    next: { 1: checkCode, 2: nameHousehold, 3: chooseSignIn, 4: create }[step],
  };
}
