import { failureTexts } from "../failures";
import { useText } from "../language";
import { Notice } from "../parts/Notice";
import { Offer } from "../parts/Offer";
import { SignOut } from "../parts/SignOut";
import { TryAgain } from "../parts/TryAgain";
import { Waiting } from "../parts/Waiting";
import type { Session } from "../session";
import styles from "./Notices.module.css";

/**
 * Says why the household of whoever is signed in could not be opened, and what helps. Signing out
 * is always offered, so that nobody is locked in with it.
 */
export function NotOpened({ session }: { session: Extract<Session, { at: "signedIn" }> }) {
  const text = useText();
  const { failure, opening } = session;
  return (
    // There from the start, so that a screen reader says what appears in it.
    <div role="status">
      {failure !== null && (
        <div className={styles.notices}>
          <Notice name={text("notice.warning")}>
            <Offer button={<TryAgain failure={failure} trying={opening} />}>
              <p className={styles.what}>{text("household.notOpened")}</p>
              <p>{text(failureTexts[failure])}</p>
              {opening && <Waiting>{text("server.waiting")}</Waiting>}
            </Offer>
            <SignOut />
          </Notice>
        </div>
      )}
    </div>
  );
}
