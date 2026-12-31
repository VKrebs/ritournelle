import { failureTexts } from "../failures";
import type { Failure } from "../keeper";
import { useText } from "../language";
import { Column } from "../parts/Column";
import { Page } from "../parts/Page";
import { TryAgain } from "../parts/TryAgain";
import { Waiting } from "../parts/Waiting";

/** Nobody knows whether someone is signed in here, and nothing can be shown without that. */
export function NotReached({ failure, trying }: { failure: Failure; trying: boolean }) {
  const text = useText();
  return (
    <Page title="server.notReached">
      <Column>
        <p>{text(failureTexts[failure])}</p>
        <div>
          <TryAgain failure={failure} trying={trying} />
        </div>
        {trying && <Waiting>{text("server.waiting")}</Waiting>}
      </Column>
    </Page>
  );
}
