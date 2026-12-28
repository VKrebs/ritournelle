import { useDisplay, useShownDisplay } from "../display";
import { useText } from "../language";
import { Button } from "../parts/Button";
import styles from "./DisplaySwitch.module.css";

/** Turns the blackboard into the whiteboard and back, in one tap. */
export function DisplaySwitch() {
  const text = useText();
  const shown = useShownDisplay();
  const [, choose] = useDisplay();
  // It says what a tap does, from what is shown now.
  const label = text(shown === "dark" ? "display.toWhiteboard" : "display.toBlackboard");
  return (
    <Button
      variant="icon"
      label={label}
      onClick={() => choose(shown === "dark" ? "light" : "dark")}
    >
      {/* A circle filled by half. */}
      <svg className={styles.sign} viewBox="0 0 20 20" aria-hidden="true">
        <circle cx="10" cy="10" r="7.5" fill="none" stroke="currentColor" strokeWidth="2" />
        <path d="M10 2.5a7.5 7.5 0 0 1 0 15z" fill="currentColor" />
      </svg>
    </Button>
  );
}
