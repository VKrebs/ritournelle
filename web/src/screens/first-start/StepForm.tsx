import type { ReactNode } from "react";
import type { Answers, FirstStart } from "../../first-start";
import { type TextName, useText } from "../../language";
import { Form } from "../../parts/Form";

/** The form of a step, with what came of it. */
export function StepForm(props: { start: FirstStart; action: TextName; children: ReactNode }) {
  const text = useText();
  const { doing, problem, next } = props.start;
  return (
    <Form
      action={text(props.action)}
      onSubmit={() => void next()}
      doing={doing && text(doing)}
      message={problem?.under === "button" ? text(problem.said) : null}
    >
      {props.children}
    </Form>
  );
}

/** What every field of a step has in common. */
export function useField({ answers, change, doing, problem }: FirstStart) {
  const text = useText();
  return (part: Exclude<keyof Answers, "firstDay">) => ({
    value: answers[part],
    onChange: (value: string) => change(part, value),
    readOnly: doing !== null,
    error: problem?.under === part ? text(problem.said) : null,
  });
}
