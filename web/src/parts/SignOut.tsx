import { useState } from "react";
import { failureTexts } from "../failures";
import { type Failure, failureOf } from "../keeper";
import { useText } from "../language";
import { signOut } from "../session";
import { Button } from "./Button";
import { Offer } from "./Offer";

/** Signs out on this device. It asks nothing first, but says what it takes to come back. */
export function SignOut() {
  const text = useText();
  const [going, setGoing] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);

  async function leave() {
    setGoing(true);
    setFailure(null);
    try {
      // This is gone from the screen then.
      await signOut();
    } catch (error) {
      setFailure(failureOf(error));
      setGoing(false);
    }
  }

  return (
    <Offer
      button={
        <Button variant="outline" busy={going} onClick={leave}>
          {text("signOut.action")}
        </Button>
      }
    >
      <p>{text("signOut.needed")}</p>
      <p role="status">
        {going ? text("signOut.doing") : failure !== null && text(failureTexts[failure])}
      </p>
    </Offer>
  );
}
