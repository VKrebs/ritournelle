// What one should know about the app as it runs here: between the header and the screen, in the flow
// of the page, so that nothing is covered.
import { useState } from "react";
import { keep, kept } from "../device";
import { useText } from "../language";
import { Button } from "../parts/Button";
import { Notice } from "../parts/Notice";
import { Offer } from "../parts/Offer";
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

/** `onWayIn`: the screen itself says there that the address is not protected, and nothing else. */
export function Notices({ onWayIn = false }: { onWayIn?: boolean }) {
  const text = useText();
  const secure = window.isSecureContext;
  // Not kept, so the warning returns at the next opening.
  const [warned, setWarned] = useState(false);
  const [hinted, setHinted] = useState(() => kept(hint) !== null);
  const warning = !secure && !warned && !onWayIn;
  // Without HTTPS, an installed app would not work offline, so there is no advice to install it.
  const advice = secure && notInstalled() && !hinted;

  const closing = (remember: () => void) => (
    <Button
      variant="outline"
      onClick={() => {
        remember();
        // The button that had the focus is gone with its notice.
        focusHeading();
      }}
    >
      {text("notice.close")}
    </Button>
  );

  if (!warning && !advice) {
    return null;
  }
  return (
    <div className={styles.notices}>
      {warning && (
        <Notice name={text("notice.warning")}>
          <Offer button={closing(() => setWarned(true))}>
            <p>{text("notice.insecure")}</p>
          </Offer>
        </Notice>
      )}
      {advice && (
        <Notice name={text("notice.installation")}>
          <Offer
            button={closing(() => {
              keep(hint, "closed");
              setHinted(true);
            })}
          >
            <p>{text("notice.iphone", { name: productName })}</p>
          </Offer>
        </Notice>
      )}
    </div>
  );
}
