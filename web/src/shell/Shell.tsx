import { useEffect, useRef } from "react";
import { useAddress } from "../address";
import { type Text, useText } from "../language";
import { focusHeading } from "../parts/Page";
import { productName } from "../product";
import { screens } from "../screens";
import { Missing } from "../screens/Missing";
import { DisplaySwitch } from "./DisplaySwitch";
import { Header } from "./Header";
import { Navigation } from "./Navigation";
import { Notices } from "./Notices";
import styles from "./Shell.module.css";

/** Names the tab after the screen. The start page, `null`, has the name of the product alone. */
function setTabTitle(screen: Text | null): void {
  document.title = screen === null ? productName : `${screen} – ${productName}`;
}

/** What surrounds every screen, and the screen of the current address. */
export function Shell() {
  const text = useText();
  const address = useAddress();
  const { title, Screen } = screens.find((screen) => screen.path === address) ?? {
    title: "missing.title" as const,
    Screen: Missing,
  };
  const tabTitle = address === "/" ? null : text(title);
  const shown = useRef(address);

  useEffect(() => setTabTitle(tabTitle), [tabTitle]);

  // After a move, a screen reader says where one is. Not when the app opens.
  useEffect(() => {
    if (shown.current !== address) {
      shown.current = address;
      // Back and Forward keep the place that the browser returns to.
      focusHeading({ preventScroll: true });
    }
  }, [address]);

  return (
    <div className={styles.shell}>
      <div className={styles.top}>
        <Header />
        <div className={styles.end}>
          <Navigation />
          <span className={styles.display}>
            <DisplaySwitch />
          </span>
        </div>
      </div>
      <Notices />
      <Screen />
    </div>
  );
}
