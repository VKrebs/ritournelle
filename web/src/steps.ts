// Which of several steps is on the screen, so that the browser's own Back, which is a gesture on
// phones, goes back one step. The history has the number of each step and nothing else, and the
// address stays the same.
import { useCallback, useEffect, useRef, useState } from "react";

/** The number that the present place in the history has, if it is one of a step. */
function marked(): number | undefined {
  const { state } = window.history;
  return typeof state?.step === "number" ? state.step : undefined;
}

type Options = {
  /** Whether the steps are what the app is about now. */
  active: boolean;
  /** Whether something is being done, which nobody should leave. */
  busy: boolean;
  /** Someone went back with the browser. */
  onBack: () => void;
};

/**
 * Gives the step, from 1, and the way to another one. `mark` is to be called when the screen of the
 * steps appears, also after a look at another page.
 */
export function useSteps(options: Options) {
  const { active } = options;
  const [step, setStep] = useState(1);
  const at = useRef(1);
  /** How many places right behind the present one are steps too. */
  const behind = useRef(0);
  const latest = useRef(options);
  latest.current = options;

  const show = useCallback((next: number) => {
    at.current = next;
    setStep(next);
  }, []);

  const goTo = useCallback(
    (next: number) => {
      const from = at.current;
      show(next);
      if (next < from && behind.current >= from - next) {
        behind.current -= from - next;
        window.history.go(next - from);
      } else if (next < from) {
        behind.current = 0;
        window.history.replaceState({ step: next }, "");
      }
      for (let one = from + 1; one <= next; one += 1) {
        behind.current += 1;
        window.history.pushState({ step: one }, "");
      }
    },
    [show],
  );

  const mark = useCallback(() => {
    if (marked() !== at.current) {
      behind.current = 0;
      window.history.replaceState({ step: at.current }, "");
    }
  }, []);

  useEffect(() => {
    if (!active) {
      return;
    }
    const move = () => {
      const to = marked();
      if (to === undefined || to === at.current) {
        return;
      }
      if (to > at.current) {
        // A step that nobody has reached since, by Forward or from before the page was loaded.
        window.history.back();
      } else if (latest.current.busy) {
        window.history.go(at.current - to);
      } else {
        behind.current = Math.max(0, behind.current - (at.current - to));
        show(to);
        latest.current.onBack();
      }
    };
    window.addEventListener("popstate", move);
    return () => {
      window.removeEventListener("popstate", move);
      // What comes now has one place in the history, so that Back leads out of it.
      if (marked() === at.current && behind.current > 0) {
        window.history.go(-behind.current);
      }
      behind.current = 0;
      show(1);
    };
  }, [active, show]);

  return { step, goTo, mark };
}
