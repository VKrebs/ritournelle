import { failureTexts } from "../failures";
import { useText } from "../language";
import { Page } from "../parts/Page";
import { LoadAgain } from "../parts/TryAgain";
import styles from "./SignIn.module.css";

/** The browser did not delete the keys of whoever signed out, so nobody can sign in here now. */
export function KeysLeft() {
  const text = useText();
  return (
    <Page title="signOut.keysLeft">
      <div className={styles.column}>
        <p>{text(failureTexts.not_deleted)}</p>
        <div>
          <LoadAgain />
        </div>
      </div>
    </Page>
  );
}
