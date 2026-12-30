import { needsLoading } from "../failures";
import type { Failure } from "../keeper";
import { useText } from "../language";
import { tryAgain } from "../session";
import { Button } from "./Button";

/** What helps after this failure to open the household, or to find out who is here. */
export function TryAgain({ failure, trying }: { failure: Failure; trying: boolean }) {
  const text = useText();
  return needsLoading(failure) ? (
    <LoadAgain />
  ) : (
    <Button variant="outline" busy={trying} onClick={tryAgain}>
      {text("server.tryAgain")}
    </Button>
  );
}

export function LoadAgain() {
  const text = useText();
  return (
    <Button variant="outline" onClick={() => window.location.reload()}>
      {text("server.loadAgain")}
    </Button>
  );
}
