import { useText } from "../language";
import { Button } from "../parts/Button";
import { Buttons, Column } from "../parts/Column";
import { focusHeading, Page } from "../parts/Page";
import { tryAgain } from "../session";

/**
 * A server without a household, where this device was in one. A new one would only hide what is
 * wrong, so the person decides.
 */
export function Emptied({ onBeginAnew }: { onBeginAnew: () => void }) {
  const text = useText();
  return (
    <Page title="start.emptiedTitle">
      <Column>
        <p>{text("start.emptied")}</p>
        <Buttons>
          <Button variant="outline" onClick={tryAgain}>
            {text("server.tryAgain")}
          </Button>
          <Button
            variant="outline"
            onClick={() => {
              onBeginAnew();
              // Once the first step is there: the button that had the focus is gone.
              requestAnimationFrame(() => focusHeading());
            }}
          >
            {text("start.anew")}
          </Button>
        </Buttons>
      </Column>
    </Page>
  );
}
