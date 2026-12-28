// What one should know about the app as it runs here: between the header and the screen, in the flow
// of the page, so that nothing is covered.
import { useState } from "react";
import { keep, kept } from "../device";
import { useText } from "../language";
import { Notice } from "../parts/Notice";
import { focusHeading } from "../parts/Page";
import { productName } from "../product";
import styles from "./Notices.module.css";

/** Kept once the hint about installing was closed. */
const hint = "install-hint";

/**
 * Whether Apple's browser on an iPhone or iPad says that the app was not opened from the Home
 * Screen. No other browser says anything, but Safari on a Mac may, which has no touch screen.
 */
function notInstalled(): boolean {
  const { standalone } = navigator as Navigator & { standalone?: boolean };
  return standalone === false && navigator.maxTouchPoints > 1;
}

export function Notices() {
  const text = useText();
  const secure = window.isSecureContext;
  // Not kept, so the warning returns at the next opening.
  const [warned, setWarned] = useState(false);
  const [hinted, setHinted] = useState(() => kept(hint) !== null);
  const warning = !secure && !warned;
  // Without HTTPS, an installed app would not work offline, so there is no advice to install it.
  const advice = secure && notInstalled() && !hinted;

  // The button that had the focus is gone with its notice.
  function close(remember: () => void) {
    remember();
    focusHeading();
  }

  if (!warning && !advice) {
    return null;
  }
  return (
    <div className={styles.notices}>
      {warning && (
        <Notice name={text("notice.warning")} onClose={() => close(() => setWarned(true))}>
          {text("notice.insecure")}
        </Notice>
      )}
      {advice && (
        <Notice
          name={text("notice.installation")}
          onClose={() =>
            close(() => {
              keep(hint, "closed");
              setHinted(true);
            })
          }
        >
          {text("notice.iphone", { name: productName })}
        </Notice>
      )}
    </div>
  );
}
