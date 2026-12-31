import { useText } from "../language";
import { screens } from "../screens";
import { Missing } from "../screens/Missing";
import type { Session } from "../session";
import { useTabTitle } from "./arrival";
import { DisplaySwitch } from "./DisplaySwitch";
import { Header } from "./Header";
import { Navigation } from "./Navigation";
import { Notices } from "./Notices";
import { NotOpened } from "./NotOpened";
import styles from "./Shell.module.css";

type Props = { address: string; session: Extract<Session, { at: "signedIn" }> };

/** What surrounds every screen of whoever is signed in, and the screen of the address. */
export function Shell({ address, session }: Props) {
  const text = useText();
  const { title, Screen } = screens.find((screen) => screen.path === address) ?? {
    title: "missing.title" as const,
    Screen: Missing,
  };
  // The start page has the name of the product alone.
  useTabTitle(address === "/" ? null : text(title));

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
      <NotOpened session={session} />
      <Notices />
      <Screen />
    </div>
  );
}
