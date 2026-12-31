// What happens as one gets to another screen: the name of the tab, and the place of the focus.
import { useEffect, useRef } from "react";
import type { Text } from "../language";
import { focusHeading } from "../parts/Page";
import { productName } from "../product";
import type { Session } from "../session";

/** Names the tab after the screen. With `null` it has the name of the product alone. */
export function useTabTitle(screen: Text | null): void {
  useEffect(() => {
    document.title = screen === null ? productName : `${screen} – ${productName}`;
  }, [screen]);
}

/** After a move to another screen, a screen reader says where one is. Not when the app opens. */
export function useArrival(at: Session["at"], address: string): void {
  const last = useRef({ at, address });
  useEffect(() => {
    const before = last.current;
    last.current = { at, address };
    if (before.address !== address) {
      // Back and Forward keep the place that the browser returns to.
      focusHeading({ preventScroll: true });
    } else if (before.at !== at && before.at !== "asking") {
      // Another screen at the same address, so nobody has been there yet.
      window.scrollTo(0, 0);
      focusHeading();
    }
  }, [at, address]);
}
