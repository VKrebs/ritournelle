import { useEffect, useState } from "react";
import { loadCore } from "../core";
import { type Display, useDisplay } from "../display";
import { type TextName, useText } from "../language";
import { Page } from "../parts/Page";
import styles from "./Household.module.css";

const displays: readonly { display: Display; name: TextName }[] = [
  { display: "dark", name: "display.blackboard" },
  { display: "light", name: "display.whiteboard" },
  { display: "device", name: "display.device" },
];

export function Household() {
  const text = useText();
  const [display, setDisplay] = useDisplay();
  // The version is here until the page About has it. Not there while loading, and `null` if it
  // cannot be had. The words are chosen when drawing.
  const [version, setVersion] = useState<string | null>();

  useEffect(() => {
    loadCore()
      .then((core) => setVersion(core.version()))
      .catch((error: unknown) => {
        console.error(error);
        setVersion(null);
      });
  }, []);

  return (
    <Page title="household.title">
      <p>{text("household.empty")}</p>
      <fieldset className={styles.group}>
        {/* The heading of the section names the group. */}
        <legend className={styles.legend}>
          <h2>{text("household.appearance")}</h2>
        </legend>
        <div className={styles.choices}>
          {displays.map((choice) => (
            <label key={choice.display} className={styles.choice}>
              <input
                type="radio"
                name="display"
                className={styles.radio}
                checked={display === choice.display}
                onChange={() => setDisplay(choice.display)}
              />
              {text(choice.name)}
            </label>
          ))}
        </div>
      </fieldset>
      <p role="status" data-testid="core-version">
        {version === undefined ? text("version.loading") : (version ?? text("version.unavailable"))}
      </p>
    </Page>
  );
}
