import { failureTexts } from "../failures";
import { useText } from "../language";
import { Column } from "../parts/Column";
import { Page } from "../parts/Page";
import { LoadAgain } from "../parts/TryAgain";

/** The browser did not delete the keys of whoever signed out, so nobody can sign in here now. */
export function KeysLeft() {
  const text = useText();
  return (
    <Page title="signOut.keysLeft">
      <Column>
        <p>{text(failureTexts.not_deleted)}</p>
        <div>
          <LoadAgain />
        </div>
      </Column>
    </Page>
  );
}
