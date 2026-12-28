import { type Display, useDisplay } from "../display";
import { type TextName, useText } from "../language";
import { Page } from "../parts/Page";
import { StandaloneLink } from "../parts/StandaloneLink";
import styles from "./Household.module.css";

const displays: readonly { display: Display; name: TextName }[] = [
  { display: "dark", name: "display.blackboard" },
  { display: "light", name: "display.whiteboard" },
  { display: "device", name: "display.device" },
];

export function Household() {
  const text = useText();
  const [display, setDisplay] = useDisplay();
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
      {/* The pages about the app itself, which is why they are not in the navigation. */}
      <div className={styles.pages}>
        <StandaloneLink to="/about">{text("about.title")}</StandaloneLink>
        <StandaloneLink to="/server-knows">{text("serverKnows.title")}</StandaloneLink>
      </div>
    </Page>
  );
}
