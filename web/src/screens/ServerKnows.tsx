// What the server can learn about a household. A change that lets the server or another company
// learn something new changes this page in the same change.
import { type TextName, useText } from "../language";
import { Page } from "../parts/Page";
import styles from "./ServerKnows.module.css";

// One name for each sentence, so that a change can add or remove one. `e2e/server-knows.spec.ts`
// says what backs each, and compares it with the data, the log and the requests of a real server.
const sections: readonly { title: TextName; sentences: readonly TextName[] }[] = [
  {
    title: "serverKnows.can",
    sentences: [
      "serverKnows.canMembers",
      "serverKnows.canTimes",
      "serverKnows.canSessions",
      "serverKnows.canChanges",
      "serverKnows.canDevices",
    ],
  },
  {
    title: "serverKnows.cannot",
    sentences: [
      "serverKnows.cannotNames",
      "serverKnows.cannotPassword",
      "serverKnows.cannotChoices",
    ],
  },
  { title: "serverKnows.trust", sentences: ["serverKnows.trustApp", "serverKnows.trustProxy"] },
  { title: "serverKnows.optional", sentences: ["serverKnows.optionalNone"] },
];

export function ServerKnows() {
  const text = useText();
  return (
    <Page title="serverKnows.title">
      {sections.map(({ title, sentences }) => (
        <section key={title} className={styles.section}>
          <h2>{text(title)}</h2>
          <ul className={styles.list}>
            {sentences.map((sentence) => (
              <li key={sentence}>{text(sentence)}</li>
            ))}
          </ul>
        </section>
      ))}
    </Page>
  );
}
